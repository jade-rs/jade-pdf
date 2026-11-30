//! 解析時の座標を変えず、Wordの22in上限に合わせて出力OOXMLを等比縮小する。
use crate::{ConvertError, ParsedDocument, QualityReport};
use docx_rs::XMLDocx;
use jade_pdf2docx_parser::{ParseError, QualityIssue};
use quick_xml::{
    Reader, Writer,
    events::{BytesStart, Event},
};
use std::collections::BTreeMap;

mod parts;
mod xml;

/// Wordが許容するページ各辺の最大値（22in、twips）。
const MAX_TWIPS: u32 = 31_680;

/// 1つのsectionの縮小率と、明示または継承されたheader/footer参照。
#[derive(Clone, Default)]
struct Plan {
    /// 元ページの長辺。上限以下なら1倍として扱う。
    longest: u32,
    /// (要素名、default/first/even)からpackage内relationship IDへの対応。
    references: BTreeMap<(String, String), String>,
}

impl Plan {
    /// 各長さを同一の有理数倍率で丸め、位置の符号とゼロを維持する。
    fn length(&self, value: i64, positive: bool) -> i64 {
        if self.longest <= MAX_TWIPS {
            return value;
        }
        let numerator = i128::from(value) * i128::from(MAX_TWIPS);
        let half = i128::from(self.longest) / 2;
        let scaled = (numerator + if value < 0 { -half } else { half }) / i128::from(self.longest);
        let scaled = scaled as i64;
        if positive && value > 0 {
            scaled.max(1)
        } else {
            scaled
        }
    }
}

/// 解析診断にWord固有の原寸変更を加える。PDF解析結果自体や文字・幾何は変更しない。
pub fn docx_quality_report(parsed: &ParsedDocument) -> QualityReport {
    let mut report = parsed.quality.clone();
    for page in &parsed.pages {
        if is_oversized(page) {
            let issue = QualityIssue::PageResizedForWord {
                page: page.page_number,
            };
            if !report.issues.contains(&issue) {
                report.issues.push(issue);
            }
        }
    }
    report
}

/// 原本ページがWordの1ページに原寸で収まらないか調べる。
pub(super) fn is_oversized(page: &crate::ParsedPage) -> bool {
    crate::parsed_page_size_twips(page).is_some_and(|(w, h)| w.max(h) > MAX_TWIPS)
}

/// 変換前にWord診断を記録し、strictではレイアウトやOCRを開始せず拒否する。
pub(super) fn assess(parsed: &mut ParsedDocument, strict: bool) -> Result<(), ConvertError> {
    parsed.quality = docx_quality_report(parsed);
    if strict && !parsed.quality.issues.is_empty() {
        return Err(ParseError::QualityRejected {
            path: parsed.path.clone(),
            report: parsed.quality.clone(),
        }
        .into());
    }
    Ok(())
}

/// 書式を整える走査で用紙寸法も読み、必要なら画像とfontを複製せずに縮小する。
pub(super) fn fit(package: &mut XMLDocx) -> Result<(), ConvertError> {
    let mut plans = ordered_plans(package)?;
    if !plans.iter().any(|plan| plan.longest > MAX_TWIPS) {
        return Ok(());
    }
    parts::fit_references(package, &mut plans)?;
    package.document = xml::scale(&package.document, &plans, true)?;
    // 縮小処理が補った文字サイズと参照にも定義順を適用する。
    crate::word_property_order::apply(package, |_| Ok(()))
}

/// 先行する節の参照を引き継ぎ、本文の各節を原順で計画する。
fn ordered_plans(package: &mut XMLDocx) -> Result<Vec<Plan>, ConvertError> {
    let mut plans = Vec::<Plan>::new();
    crate::word_property_order::apply(package, |section| {
        let mut plan = Plan {
            references: plans
                .last()
                .map(|previous| previous.references.clone())
                .unwrap_or_default(),
            ..Plan::default()
        };
        read_section(section, &mut plan)?;
        plans.push(plan);
        Ok(())
    })?;
    Ok(plans)
}

/// 確認済みの節書式だけを読み、寸法と明示のヘッダー・フッターを抽出する。
fn read_section(section: &[u8], plan: &mut Plan) -> Result<(), ConvertError> {
    let mut reader = Reader::from_reader(section);
    // 呼び出し側で開閉を確認したw:sectPrの子だけを調べる。
    reader.read_event().map_err(error)?;
    loop {
        match reader.read_event().map_err(error)? {
            Event::Empty(ref e) if e.name().as_ref() == b"w:pgSz" => {
                plan.longest = attr(e, b"w:w")?
                    .parse::<u32>()
                    .map_err(error)?
                    .max(attr(e, b"w:h")?.parse::<u32>().map_err(error)?);
            }
            Event::Empty(ref e)
                if matches!(
                    e.name().as_ref(),
                    b"w:headerReference" | b"w:footerReference"
                ) =>
            {
                let tag = String::from_utf8(e.name().as_ref().to_vec()).map_err(error)?;
                plan.references
                    .insert((tag, attr(e, b"w:type")?), attr(e, b"r:id")?);
            }
            Event::Start(ref e) => {
                reader.read_to_end(e.name()).map_err(error)?;
            }
            Event::End(_) | Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

/// 制御されたOOXMLの必須属性をUTF-8で取得する。
fn attr(e: &BytesStart<'_>, key: &[u8]) -> Result<String, ConvertError> {
    let attribute = e
        .try_get_attribute(key)
        .map_err(error)?
        .ok_or_else(|| error("missing OOXML attribute"))?;
    String::from_utf8(attribute.value.into_owned()).map_err(error)
}

/// OOXML処理の失敗を変換エラーに統一する。
fn error(message: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("Word page fit: {message}"))
}

/// 属性を適切にescapeして小さな空要素を書き込む。
fn empty(
    writer: &mut Writer<Vec<u8>>,
    name: &str,
    attributes: &[(&str, &str)],
) -> Result<(), ConvertError> {
    let mut element = BytesStart::new(name);
    for &(key, value) in attributes {
        element.push_attribute((key, value));
    }
    writer.write_event(Event::Empty(element)).map_err(error)
}

#[cfg(test)]
mod tests;
