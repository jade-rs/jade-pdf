//! 文字認識の結果JSONを、ページ画像上の行へ変換する。
//!
//! 専用の `lines` 形式と、Google Cloud Visionが公開する `fullTextAnnotation` を受け付ける。
use serde::Deserialize;
use serde_json::Value;

/// ページ画像の左上を原点とする認識行。
#[derive(Debug, PartialEq, Deserialize)]
pub(crate) struct Line {
    /// 認識した本文。
    pub(crate) text: String,
    /// 画素単位の [左, 上, 右, 下]。
    pub(crate) bounds: [f64; 4],
}

/// 専用形式の全体。
#[derive(Deserialize)]
struct Lines {
    /// 読む順に並んだ行。
    lines: Vec<Line>,
}

/// 結果を読む。形式を判別できない応答は、文字のない画像とみなさず失敗にする。
pub(crate) fn parse(bytes: &[u8]) -> Result<Vec<Line>, String> {
    let invalid = |error: serde_json::Error| format!("invalid OCR output: {error}");
    let mut value: Value = serde_json::from_slice(bytes).map_err(invalid)?;
    // 要求が一件でも、応答全体を配列で包むサービスがある。
    if let Some([single]) = value.as_array().map(Vec::as_slice) {
        value = single.clone();
    }
    if value.get("lines").is_some() {
        return serde_json::from_value::<Lines>(value)
            .map(|response| response.lines)
            .map_err(invalid);
    }
    let response = match value.get("responses").and_then(Value::as_array) {
        Some(responses) => match responses.as_slice() {
            [response] => response,
            _ => return Err("OCR output must contain one response per image".into()),
        },
        None if value.get("fullTextAnnotation").is_some() => &value,
        None => return Err("OCR output has neither lines nor fullTextAnnotation".into()),
    };
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        return Err(format!("OCR service reported an error: {error}"));
    }
    let mut output = Vec::new();
    for page in items(&response["fullTextAnnotation"], "pages") {
        for block in items(page, "blocks") {
            for paragraph in items(block, "paragraphs") {
                paragraph_lines(paragraph, &mut output)?;
            }
        }
    }
    Ok(output)
}

/// 配列の項目を読む。省略は空として扱う。
fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

/// 段落を、認識器が示した改行の位置で行に分ける。
fn paragraph_lines(paragraph: &Value, output: &mut Vec<Line>) -> Result<(), String> {
    let mut text = String::new();
    let mut area: Option<[f64; 4]> = None;
    let mut finish = |text: &mut String, area: &mut Option<[f64; 4]>| {
        if let Some(bounds) = area.take()
            && !text.trim().is_empty()
        {
            output.push(Line {
                text: text.trim_end().into(),
                bounds,
            });
        }
        text.clear();
    };
    for word in items(paragraph, "words") {
        for symbol in items(word, "symbols") {
            // 記号の位置がなければ、それを含む語の位置を使う。
            let bounds = rectangle(symbol)
                .or_else(|| rectangle(word))
                .ok_or("OCR output has a symbol without a bounding box")?;
            area = Some(area.map_or(bounds, |area| {
                [
                    area[0].min(bounds[0]),
                    area[1].min(bounds[1]),
                    area[2].max(bounds[2]),
                    area[3].max(bounds[3]),
                ]
            }));
            text.push_str(symbol["text"].as_str().unwrap_or_default());
            // 種別は名前か番号で書かれる。
            let kind = &symbol["property"]["detectedBreak"]["type"];
            match (kind.as_str(), kind.as_u64()) {
                (Some("SPACE" | "SURE_SPACE"), _) | (_, Some(1 | 2)) => text.push(' '),
                (Some("EOL_SURE_SPACE" | "LINE_BREAK"), _) | (_, Some(3 | 5)) => {
                    finish(&mut text, &mut area);
                }
                (Some("HYPHEN"), _) | (_, Some(4)) => {
                    text.push('-');
                    finish(&mut text, &mut area);
                }
                _ => (),
            }
        }
    }
    finish(&mut text, &mut area);
    Ok(())
}

/// 四隅を囲む矩形を返す。0の座標は応答で省かれる。
fn rectangle(value: &Value) -> Option<[f64; 4]> {
    items(&value["boundingBox"], "vertices")
        .iter()
        .map(|vertex| ["x", "y"].map(|axis| vertex[axis].as_f64().unwrap_or(0.0)))
        .fold(None, |area: Option<[f64; 4]>, [x, y]| {
            Some(area.map_or([x, y, x, y], |area| {
                [
                    area[0].min(x),
                    area[1].min(y),
                    area[2].max(x),
                    area[3].max(y),
                ]
            }))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 一つの記号を作る。
    fn symbol(text: &str, x: u32, kind: Value) -> Value {
        json!({
            "text": text,
            "property": {"detectedBreak": {"type": kind}},
            "boundingBox": {"vertices": [{"x": x, "y": 10}, {"x": x + 8}, {"x": x + 8, "y": 20}]}
        })
    }

    /// Cloud Visionの改行と空白を、名前でも番号でも同じ行にする。
    #[test]
    fn vision_paragraphs_are_split_at_detected_breaks() {
        for (space, line) in [(json!("SPACE"), json!("LINE_BREAK")), (json!(1), json!(5))] {
            let annotation = json!({"fullTextAnnotation": {"pages": [{"blocks": [{"paragraphs": [{
                "words": [
                    {"symbols": [symbol("A", 5, space), symbol("B", 20, line)]},
                    {"symbols": [symbol("字", 40, Value::Null)]}
                ]
            }]}]}]}});
            let expected = [
                Line {
                    text: "A B".into(),
                    bounds: [5., 0., 28., 20.],
                },
                Line {
                    text: "字".into(),
                    bounds: [40., 0., 48., 20.],
                },
            ];
            for value in [
                annotation.clone(),
                json!([{"responses": [annotation]}]),
                json!({"responses": [annotation]}),
            ] {
                assert_eq!(parse(value.to_string().as_bytes()).unwrap(), expected);
            }
        }
    }

    /// 失敗と未知の形は、文字のない画像と区別する。
    #[test]
    fn errors_and_unknown_shapes_are_not_empty_pages() {
        assert_eq!(parse(br#"{"responses":[{}]}"#).unwrap(), []);
        for value in [
            "{}",
            "[]",
            r#"{"responses":[]}"#,
            r#"{"responses":[{"error":{"code":7}}]}"#,
            r#"{"lines":[{"text":"x"}]}"#,
        ] {
            assert!(parse(value.as_bytes()).is_err(), "{value}");
        }
    }
}
