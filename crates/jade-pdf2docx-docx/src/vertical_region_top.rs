//! 段の後に続けて組む全高の範囲（[`vertical_pages::FullHeightRegion`]）の、上端の高さを求める。
//!
//! 全高の範囲は続きの section なので、前の段の最後の行のすぐ後から始まる。範囲の最初の見出しや行の
//! 前の空きをほかの段と同じ「最初の段の上端」から測ると、空きが失われ、見出しの字が用紙に固定した
//! 帯の線へ寄る（官報 0044・0756 の「省令」）。

use crate::{ParsedPage, StructuredBlock, vertical_pages};

/// 最後の段に置いた全高の範囲の上端（回した座標、pt）。前の段の最も下のブロックの下端で、
/// 前の段に何も無ければ `None`。
///
/// 段は 1 段の高さずつ下に積み、全高の範囲だけは区切りの罫線の端を段の上端にそろえてある。
pub(crate) fn region_top(
    page: &ParsedPage,
    region: &vertical_pages::FullHeightRegion,
    blocks: &[StructuredBlock],
) -> Option<f32> {
    let last = vertical_pages::tier_count(page).checked_sub(1)?;
    if region.first || last == 0 {
        return None;
    }
    let end = blocks
        .iter()
        .filter(|block| vertical_pages::tier_of(page, block.top_y()) < last)
        // 段の下端の行の字は次の段へわずかに出ることがあるので、段は上端で決める。
        .map(|block| {
            block.bottom_y() - block.top_y() + vertical_pages::in_first_tier(page, block.top_y())
        })
        .filter(|end| end.is_finite())
        .reduce(f32::min)?;
    // 最初の段の高さで `region.rows.0` が最初の段の下端なので、そこからの距離を範囲の上端に移す。
    let first_bottom = vertical_pages::band_bottom(page, 0);
    let rule_end = first_bottom + region.rows.0;
    Some(vertical_pages::band_bottom(page, last - 1) + (end - rule_end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ParagraphAlignment, StructuredTextLine};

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
                runs: Vec::new(),
                split_from_row: false,
                text: String::new(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        }
    }

    /// 上下 2 段の後に全高の範囲が続く、幅 600pt のページ。
    fn page() -> ParsedPage {
        ParsedPage {
            page_number: 0,
            width: 842.,
            height: 1800.,
            rotation: vertical_pages::MARK + 3 * 360,
        }
    }

    /// 区切りの罫線が左から 222pt で終わる全高の範囲。
    fn region(first: bool) -> vertical_pages::FullHeightRegion {
        vertical_pages::FullHeightRegion {
            rule_x: 425.,
            rows: (222., 549.),
            first,
            frame: None,
            tier_frame: None,
        }
    }

    /// 全高の範囲は、前の段の最後の行の下端から始まる。範囲の上端 600 は区切りの罫線の端
    /// （左から 222pt）なので、罫線の端より 4pt 手前で終わる段からは 604 になる。
    #[test]
    fn the_region_starts_where_the_last_line_of_the_tiers_ends() {
        // 段落の下端は上端から 1 行の字の高さだけ下。
        let line = paragraph(0.);
        let height = line.top_y() - line.bottom_y();
        let blocks = [
            paragraph(1200. + 540.),
            paragraph(600. + 226. + height),
            paragraph(590.),
        ];
        assert_eq!(region_top(&page(), &region(false), &blocks), Some(604.));
    }

    /// 全高の範囲を先に読むページと、前の段に何も無いページでは求めない。
    #[test]
    fn a_leading_region_has_no_preceding_tiers() {
        let blocks = [paragraph(1740.), paragraph(590.)];
        assert_eq!(region_top(&page(), &region(true), &blocks), None);
        assert_eq!(region_top(&page(), &region(false), &blocks[1..]), None);
    }
}
