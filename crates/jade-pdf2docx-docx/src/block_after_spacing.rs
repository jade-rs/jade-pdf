//! 表・画像の前の段落の後に置く空きを、原本のブロックの位置から求める。
use super::*;

/// 表・画像の直前の段落ごとに、後の空き（twips）を返す（それ以外は `None`）。
///
/// 空きは、それまでに組んだブロックの一番下から次のブロックの上端までを測る（前の図の横に
/// ある行の後に、図の高さを重ねて空けない）。縦書きのページで次のブロックが後の段にあるときは、
/// 段の区切り（改段や section の区切り）が送るので空きを置かない。
pub(super) fn paragraph_after_spacing(
    blocks: &[StructuredBlock],
    vertical: Option<&ParsedPage>,
) -> Vec<Option<u32>> {
    blocks
        .iter()
        .enumerate()
        .scan(f32::INFINITY, |lowest, (index, block)| {
            *lowest = lowest.min(block.bottom_y());
            Some(match (block, blocks.get(index + 1)) {
                (
                    StructuredBlock::Paragraph { .. },
                    Some(next @ (StructuredBlock::Table { .. } | StructuredBlock::Image { .. })),
                ) if vertical.is_none_or(|page| {
                    vertical_pages::tier_of(page, next.top_y())
                        <= vertical_pages::tier_of(page, block.top_y())
                }) =>
                {
                    pdf_vertical_blank_gap_between_y(*lowest, next.top_y())
                }
                _ => None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 回した座標で上端 `top_y` に置いた、8pt の一行の段落。
    fn paragraph(top_y: f32) -> StructuredBlock {
        StructuredBlock::Paragraph {
            top_y,
            flow_index: 0,
            line: StructuredTextLine {
                top_y,
                left_x: 100.,
                right_x: 200.,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: "この内閣官房令は、令和八年十月一日から施行する。".into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..StructuredTextStyle::default()
                    },
                }],
                split_from_row: false,
                text: "この内閣官房令は、令和八年十月一日から施行する。".into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        }
    }

    /// 回した座標で上端 `top_y`、高さ 20pt の画像。
    fn image(top_y: f32) -> StructuredBlock {
        StructuredBlock::Image {
            order_index: 0,
            band_rank: (false, 0),
            top_y,
            image: ParsedImageElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: 100.,
                    y0: top_y - 20.,
                    x1: 200.,
                    y1: top_y,
                },
                png_bytes: Vec::new(),
                width_px: 1,
                height_px: 1,
                floating: false,
                first_page_paint: false,
                rotation_degrees: 0,
            },
            image_index: 0,
        }
    }

    /// 3 段の縦書きのページ（回した座標の高さ 900pt、1 段 300pt）。
    fn vertical_page() -> ParsedPage {
        ParsedPage {
            page_number: 0,
            width: 800.,
            height: 900.,
            rotation: vertical_pages::MARK + 3 * 360,
        }
    }

    /// 段の最後の段落の後に、次の段の見出しの表までの空きを置くと、段の区切りより先へ行を
    /// 送り、後の section を次のページへ押し出す（官報 0756 の「省令」の見出しの前の附則）。
    #[test]
    fn a_block_in_a_later_tier_takes_no_gap_after_the_paragraph() {
        let page = vertical_page();
        let blocks = [paragraph(450.), image(150.)];
        assert_eq!(paragraph_after_spacing(&blocks, Some(&page)), [None, None]);
    }

    /// 同じ段の表・画像の前は、原本の空きを置く。横書きのページは段を見ない。
    #[test]
    fn a_block_in_the_same_tier_keeps_the_source_gap() {
        let page = vertical_page();
        let blocks = [paragraph(450.), image(420.)];
        assert_eq!(
            paragraph_after_spacing(&blocks, Some(&page)),
            [Some(440), None]
        );
        let blocks = [paragraph(450.), image(150.)];
        assert_eq!(paragraph_after_spacing(&blocks, None), [Some(5840), None]);
    }
}
