//! 様式画像と、その脇の縦書き注記を、原本の用紙座標に置く。
use super::*;

/// 注記一つに属する原本の位置と文字片。
struct Caption {
    /// 字の範囲（回転前の原本座標）。
    bounds: ParsedBounds,
    /// 上から下の順の文字片。
    members: Vec<usize>,
}

/// 画像と縦書き注記が互いに独立して置かれたページを復元する。
pub(super) fn extract(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    drawings: &mut source_chart_package::Drawings,
) -> bool {
    if drawings.contains_key(&page) {
        return false;
    }
    let Some((height, captions)) = layout(source, page) else {
        return false;
    };
    let Some(id) = u32::try_from(page)
        .ok()
        .and_then(|page| page.checked_mul(32))
        .and_then(|page| 1_120_000_000u32.checked_add(page))
        .filter(|&id| id.checked_add(32).is_some())
    else {
        return false;
    };
    let mut xml = String::new();
    let mut used = BTreeSet::new();
    for (offset, caption) in captions.iter().enumerate() {
        let Some(drawing) = upright_table_frames::vertical_drawing(
            source,
            spacing,
            page,
            height,
            caption.bounds,
            &caption.members,
            id + offset as u32,
        ) else {
            return false;
        };
        xml.push_str(&drawing);
        used.extend(caption.members.iter().copied());
    }
    let mut index = 0;
    source.text_elements.retain(|_| {
        let keep = !used.contains(&index);
        index += 1;
        keep
    });
    for image in source
        .image_elements
        .iter_mut()
        .filter(|image| image.page == page)
    {
        image.floating = true;
    }
    drawings.insert(page, xml);
    true
}

/// 独立した様式画像、柱と短い縦書き注記だけのページを選ぶ（用紙全体の背景はあってもよい）。
///
/// 注記は括弧で囲んだもの（「［様式］」）か、画像の脇の縦の行（官報 1324 の様式の改正文）。縦の行を
/// 本文に流すと、画像がページを占めるので、ページの下の罫線の上に横書きで組まれる。
fn layout(source: &ParsedDocument, page: usize) -> Option<(f32, Vec<Caption>)> {
    let geometry = source.pages.iter().find(|p| p.page_number == page)?;
    if geometry.rotation != 0
        || source
            .quality
            .issues
            .contains(&jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page })
    {
        return None;
    }
    let images = source
        .image_elements
        .iter()
        .filter(|image| image.page == page)
        .take(17)
        .collect::<Vec<_>>();
    if !(1..=16).contains(&images.len())
        || images
            .iter()
            .any(|image| !image_anchor::verified_page_frame(image, geometry))
    {
        return None;
    }
    let mut backgrounds = 0;
    let pictures = images
        .into_iter()
        .filter_map(|image| {
            if image.first_page_paint && is_page_sized_image(source, image) {
                backgrounds += 1;
                None
            } else {
                Some(image.bounds)
            }
        })
        .collect::<Vec<_>>();
    if backgrounds > 1
        || pictures.iter().enumerate().any(|(i, &a)| {
            pictures[..i]
                .iter()
                .any(|&b| source_image_rows::overlap(a, b))
        })
    {
        return None;
    }
    let art_top = pictures.iter().map(|picture| picture.y1).reduce(f32::max)?;
    let divider = source
        .graphics
        .iter()
        .filter(|line| line.page == page && !line.dashed)
        .map(|line| normalized_bounds(line.bounds))
        .filter(|b| {
            b.y1 - b.y0 <= 1.
                && b.x1 - b.x0 >= geometry.width * 0.8
                && b.y0 >= geometry.height * 0.85
                && b.y0 > art_top
        })
        .map(|b| b.y0)
        .reduce(f32::min)?;
    let mut labels = Vec::new();
    let mut has_head = false;
    for (i, text) in source
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| text.page == page && !text.text.trim().is_empty())
    {
        let b = normalized_bounds(text.bounds);
        if b.y0 >= divider {
            has_head = true;
            continue;
        }
        if b.y1 >= divider
            || !text.font_size.is_finite()
            || text.font_size <= 0.
            || b.x1 - b.x0 > text.font_size * 1.25
            || pictures.iter().any(|&r| source_image_rows::overlap(r, b))
        {
            return None;
        }
        labels.push(i);
    }
    if !has_head || !(1..=32).contains(&labels.len()) {
        return None;
    }
    let captions = bracketed_captions(&source.text_elements, labels.clone())
        .or_else(|| plain_columns(&source.text_elements, labels))?;
    if captions.iter().any(|caption| {
        pictures
            .iter()
            .any(|&picture| source_image_rows::overlap(picture, caption.bounds))
    }) {
        return None;
    }
    Some((geometry.height, captions))
}

/// 同じ縦の列を上からたどり、原本で一組の括弧に収まる文字片をまとめる。
fn bracketed_captions(texts: &[ParsedTextElement], mut labels: Vec<usize>) -> Option<Vec<Caption>> {
    let x = |i: usize| f32::midpoint(texts[i].bounds.x0, texts[i].bounds.x1);
    labels.sort_by(|&a, &b| x(a).total_cmp(&x(b)));
    let mut captions = Vec::new();
    for column in labels.chunk_by_mut(|a, b| (x(*a) - x(*b)).abs() <= 1.5) {
        column.sort_by(|&a, &b| texts[b].bounds.y1.total_cmp(&texts[a].bounds.y1));
        let mut open: Option<Caption> = None;
        for &mut i in column {
            let text = &texts[i];
            let value = text.text.trim();
            let b = normalized_bounds(text.bounds);
            if value.starts_with('［') {
                if open.is_some() {
                    return None;
                }
                open = Some(Caption {
                    bounds: b,
                    members: Vec::new(),
                });
            }
            let caption = open.as_mut()?;
            if caption.bounds.y0 - b.y1 > 1.5 * text.font_size {
                return None;
            }
            caption.bounds.x0 = caption.bounds.x0.min(b.x0);
            caption.bounds.x1 = caption.bounds.x1.max(b.x1);
            caption.bounds.y0 = caption.bounds.y0.min(b.y0);
            if caption.bounds.x1 - caption.bounds.x0 > 1.5 * text.font_size {
                return None;
            }
            caption.members.push(i);
            if value.ends_with('］') {
                let caption = open.take()?;
                if caption.bounds.y1 - caption.bounds.y0
                    < 1.5 * (caption.bounds.x1 - caption.bounds.x0)
                {
                    return None;
                }
                captions.push(caption);
            }
        }
        if open.is_some() {
            return None;
        }
    }
    Some(captions)
}

/// 縦の列一つを注記一つにまとめる（右の列から）。途中で途切れた列や、縦に並ばない字があれば
/// `None`。
fn plain_columns(texts: &[ParsedTextElement], mut labels: Vec<usize>) -> Option<Vec<Caption>> {
    let x = |i: usize| f32::midpoint(texts[i].bounds.x0, texts[i].bounds.x1);
    labels.sort_by(|&a, &b| x(b).total_cmp(&x(a)));
    labels
        .chunk_by_mut(|a, b| (x(*a) - x(*b)).abs() <= 1.5)
        .map(|column| {
            column.sort_by(|&a, &b| texts[b].bounds.y1.total_cmp(&texts[a].bounds.y1));
            let mut bounds = normalized_bounds(texts[*column.first()?].bounds);
            for &mut i in &mut *column {
                let b = normalized_bounds(texts[i].bounds);
                if bounds.y0 - b.y1 > 1.5 * texts[i].font_size {
                    return None;
                }
                bounds.x0 = bounds.x0.min(b.x0);
                bounds.x1 = bounds.x1.max(b.x1);
                bounds.y0 = bounds.y0.min(b.y0);
            }
            (bounds.y1 - bounds.y0 >= 1.5 * (bounds.x1 - bounds.x0)).then(|| Caption {
                bounds,
                members: column.to_vec(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一つの縦書き注記に属する文字片を作る。
    fn fragment(value: &str, x: f32, y: f32, height: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0: y,
                x1: x + 8.,
                y1: y + height,
            },
            baseline_y: None,
            font_size: 8.,
            font_name: None,
            fill_color: None,
            text: value.into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 同じ列の離れた注記は独立させ、一組の括弧だけを同じ枠に収める。
    #[test]
    fn bracketed_captions_follow_the_original_columns() {
        let mut parts = vec![
            fragment("略］", 291.6, 720., 16.),
            fragment("［同上］", 291.7, 380., 32.),
            fragment("［表面", 291.5, 743., 18.),
            fragment("［様式］", 536.5, 380., 32.),
        ];
        let indices = vec![0, 1, 2, 3];
        let captions = bracketed_captions(&parts, indices.clone()).unwrap();
        let members = captions
            .iter()
            .map(|caption| caption.members.as_slice())
            .collect::<Vec<_>>();
        assert_eq!(members, [&[2, 0][..], &[1][..], &[3][..]]);
        parts[0].text = "閉じていない".into();
        assert!(bracketed_captions(&parts, indices).is_none());
    }

    /// 括弧の無い縦の列は、右の列から一つずつの注記になる。途切れた列は注記にしない。
    #[test]
    fn plain_columns_become_captions_from_the_right() {
        let mut parts = vec![
            fragment("次のように", 520., 700., 40.),
            fragment("改める。", 520.2, 664., 32.),
            fragment("第十九号様式を", 541., 684., 56.),
        ];
        let captions = plain_columns(&parts, vec![0, 1, 2]).unwrap();
        let members = captions
            .iter()
            .map(|caption| caption.members.as_slice())
            .collect::<Vec<_>>();
        assert_eq!(members, [&[2][..], &[0, 1][..]]);
        parts[1].bounds.y0 = 100.;
        parts[1].bounds.y1 = 132.;
        assert!(plain_columns(&parts, vec![0, 1, 2]).is_none());
    }

    /// 官報 1324 の様式のページ。一枚の様式画像と、その右の括弧の無い縦の行を、原本の位置に置く。
    #[test]
    fn a_vertical_line_beside_one_form_picture_is_placed_at_its_source() {
        let rule = |y: f32| ParsedGraphicElement {
            page: 6,
            bounds: ParsedBounds {
                x0: 37.5,
                y0: y,
                x1: 557.5,
                y1: y,
            },
            stroke_width: 0.5,
            dashed: false,
        };
        let mut texts = vec![
            fragment("第十九号様式を次のように改める。", 541., 636., 128.),
            fragment("官報", 267.5, 788., 12.),
        ];
        texts.iter_mut().for_each(|text| text.page = 6);
        let parsed = ParsedDocument {
            path: "form.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 7,
            quality: jade_pdf2docx_parser::QualityReport { issues: vec![] },
            pages: vec![ParsedPage {
                page_number: 6,
                width: 595.,
                height: 842.,
                rotation: 0,
            }],
            text_elements: texts,
            graphics: vec![rule(49.), rule(785.)],
            fills: Vec::new(),
            source_diagonals: Vec::new(),
            image_elements: vec![ParsedImageElement {
                page: 6,
                bounds: ParsedBounds {
                    x0: 46.,
                    y0: 53.,
                    x1: 538.,
                    y1: 781.04,
                },
                png_bytes: Vec::new(),
                width_px: 656,
                height_px: 971,
                floating: false,
                first_page_paint: false,
                rotation_degrees: 0,
            }],
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
        };
        let (_, captions) = layout(&parsed, 6).unwrap();
        assert_eq!(captions.len(), 1);
        assert_eq!(captions[0].members, [0]);
        assert_eq!(captions[0].bounds.x0, 541.);
        assert_eq!(captions[0].bounds.y1, 764.);
    }
}
