//! 横書きのページの中の縦書きの公告（決算公告の囲みの横の合併公告など）を、原本の範囲に置いた
//! 縦書きのセルの表にする。和文などの正立する字を含むセルには `tbRlV` を指定する。
//!
//! 縦の字の列を横の行に組み直すと（[`vertical_blocks::transpose`]）、範囲の幅に収まらない列
//! （住所や社名の 1 列）が 2 行に折り返し、範囲からあふれてページが延びる。範囲の字だけを範囲の
//! 中で 90 度回して横書きの本文として組み、その段落を縦書きのセルに入れる（縦書きのページと
//! 同じ組み方）。セルは範囲と同じ大きさなので、ほかの本文や表とは重ならない。

use super::*;
use docx_rs::TextDirectionType;

/// 現在の段組で置ける公告と、横長の枠が成立する場合に限って置ける公告。
#[derive(Default)]
pub(super) struct Notices {
    /// 既存の段組の条件を満たす公告。
    regular: Vec<PositionedTable>,
    /// 横長の枠の構成を検証したあとで追加する公告。
    framed: Vec<PositionedTable>,
}

impl Notices {
    /// 推定済みの横書き表と本文から枠の組版が成立するページだけに候補を入れる。
    pub(super) fn extend_tables(
        self,
        tables: &mut Vec<PositionedTable>,
        parsed: &ParsedDocument,
        spacing: &SourceCharacterSpacing,
    ) {
        tables.extend(self.regular);
        if self.framed.is_empty() {
            return;
        }
        let candidates = self
            .framed
            .iter()
            .map(|table| table.page)
            .collect::<BTreeSet<_>>();
        let regular_count = tables.len();
        tables.extend(self.framed);
        let pages = text_lines_with_source_layout(parsed, tables, true, None, spacing, |page| {
            candidates.contains(&page)
        });
        let chrome = page_chrome::extract(parsed, &pages, spacing);
        let eligible = page_chrome::remove(pages, &chrome)
            .into_iter()
            .filter(|page| {
                !page.has_charts
                    && detected_text_columns_for_page(parsed, page, tables).is_none()
                    && ruled_notice_strips::page_plan(parsed, page, tables).is_some()
            })
            .map(|page| page.page)
            .collect::<BTreeSet<_>>();
        let mut index = 0;
        tables.retain(|table| {
            let keep = index < regular_count || eligible.contains(&table.page);
            index += 1;
            keep
        });
    }
}

/// 原本の縦書きの範囲から作った縦書きのセルの表を返す。範囲の字は本文に残す（段の区切りの判定が
/// 両側の字を数える）。表の範囲の字は表のものとして本文の行から外れる。
pub(super) fn extract(
    parsed: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    mut drawings: Option<&mut source_chart_package::Drawings>,
) -> Notices {
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !vertical_pages::is_vertical(page))
        .map(|page| page.page_number)
        .collect::<Vec<_>>();
    let mut tables = Notices::default();
    for page in pages {
        if let Some(drawings) = drawings.as_deref_mut()
            && landscape_forms::extract(parsed, spacing, page, drawings)
        {
            continue;
        }
        // 段の区切りをまたぐ範囲（囲みの列の間に置いた公告）は、表にすると段が分けられなくなる。
        // 段の区切りには、縦書きの範囲の脇の区切りの破線（組み直すときに置くもの）も使う。
        if let Some(drawings) = drawings.as_deref_mut()
            && illustrated_forms::extract(parsed, spacing, page, drawings)
        {
            continue;
        }
        let mut notices = vertical_blocks::notices(parsed, page);
        if let Some(drawings) = drawings.as_deref_mut()
            && upright_table_frames::extract_mixed_notice_panels(
                parsed, spacing, page, &notices, drawings,
            )
        {
            // 囲みは図形にした。囲みの外の公告は、残った字から求め直して本文に組む。
            notices = vertical_blocks::notices(parsed, page);
        }
        if notices.is_empty() {
            continue;
        }
        let frames = parsed
            .pages
            .iter()
            .find(|p| p.page_number == page && notices.len() > 1)
            .map(|p| {
                ruled_notice_strips::frames(parsed, page, parsed_page_display_size_points(p).0)
            })
            .unwrap_or_default();
        let framed = ruled_notice_strips::has_one_right_notice(&frames, &notices);
        let graphics = parsed.graphics.len();
        for (bounds, _) in &notices {
            vertical_blocks::add_separators(parsed, page, *bounds);
        }
        let (edges, extent) = column_bands::column_band_edges_and_extent(parsed, page, &[]);
        // 一つの公告が溝で二つに分かれて検出されたもの（段の区切りをまたがないもの）をまとめる。
        let notices = absorb_inner_characters(
            parsed,
            page,
            merge_split_notices(parsed, page, notices, &edges),
        );
        parsed.graphics.truncate(graphics);
        let notice_members = notices
            .iter()
            .flat_map(|(_, members)| members.iter().copied())
            .collect::<BTreeSet<_>>();
        // 重なる範囲（隣の公告の列が食い込んだもの）は、重なりの字が両方の表に入る。
        let overlapped = |bounds: &ParsedBounds| {
            notices.iter().any(|(other, _)| {
                other != bounds
                    && other.x0 < bounds.x1
                    && bounds.x0 < other.x1
                    && other.y0 < bounds.y1
                    && bounds.y0 < other.y1
            })
        };
        // 二つに分かれて検出された公告があるページは、緩めた条件を使わない（分かれた公告は横書きに
        // 組み直され、縦書きのセルにした公告と合わせると段の高さが原本を越える）。
        let beside = |a: &ParsedBounds, b: &ParsedBounds| {
            a != b
                && b.y0 < a.y1 - 1.0
                && a.y0 < b.y1 - 1.0
                && (b.x0 >= a.x1 - 1.0 || a.x0 >= b.x1 - 1.0)
        };
        let page_has_split_notice = notices
            .iter()
            .any(|(a, _)| notices.iter().any(|(b, _)| beside(a, b)));
        // 段の区切りの無いページ（官報 1271 の囲みを並べたページ）では、公告の高さで横に並ぶ
        // 公告だけを見る（ほかの高さの公告は、この公告の段の高さに関わらない）。
        let unbanded = edges.is_empty();
        let split_beside = |bounds: &ParsedBounds| {
            if unbanded {
                notices.iter().any(|(other, _)| beside(bounds, other))
            } else {
                page_has_split_notice
            }
        };

        let band_index = |bounds: ParsedBounds| {
            let center = (bounds.x0 + bounds.x1) * 0.5;
            edges.partition_point(|&edge| edge <= center)
        };
        let ruled_in_band = |bounds: ParsedBounds, ruled: ParsedBounds| {
            band_index(ruled) == band_index(bounds)
                && (!unbanded || (ruled.y0 < bounds.y1 - 1.0 && bounds.y0 < ruled.y1 - 1.0))
        };
        let ruled_notices = notices
            .iter()
            .map(|(bounds, _)| *bounds)
            .filter(|&bounds| has_rules_inside(parsed, page, bounds, unbanded))
            .collect::<Vec<_>>();
        let mut chosen = Vec::new();
        let mut reflowed = Vec::new();
        for (bounds, members) in &notices {
            let (bounds, members) = (*bounds, members.as_slice());
            if overlapped(&bounds) || ruled_notices.contains(&bounds) {
                continue;
            }
            // 公告の字に横書きの字片（見出しや社名の行など）が混ざるものは除く。
            let only_vertical = members
                .iter()
                .all(|&index| vertical_fragment(&parsed.text_elements[index]));
            let fits_band = !edges
                .iter()
                .any(|&edge| edge > bounds.x0 + 1.0 && edge < bounds.x1 - 1.0)
                && (band_of_notices(parsed, page, &edges, extent, bounds, &notice_members)
                    // 段の中で公告の上下に決算公告の囲みが並ぶ列（官報 1245 など）でも、公告の
                    // 高さで横に並ぶ字が無く、公告の範囲にほかの字が無ければ置ける（範囲の字は
                    // 表のものとして本文から外れるので、公告でない字があると落ちる）。
                    // 同じ段に罫線入りで横に組み直す公告があるときは、段の高さを保つため従来の条件を使う。
                    || (!split_beside(&bounds)
                        && only_vertical
                        && !ruled_notices
                            .iter()
                            .any(|&ruled| ruled_in_band(bounds, ruled))
                        && band_of_notices(
                            parsed,
                            page,
                            &edges,
                            extent.map(|(bottom, top)| {
                                (bottom.max(bounds.y0), top.min(bounds.y1))
                            }),
                            bounds,
                            &notice_members,
                        )));
            // 段の中で、公告の範囲そのものにほかの字が無い（囲みの中で表の横に置いた縦書きの公告。
            // 官報 0953 の決算公告の囲みの中の合併公告）。
            let clear_area = !split_beside(&bounds)
                && only_vertical
                && !ruled_notices
                    .iter()
                    .any(|&ruled| ruled_in_band(bounds, ruled))
                && clear_of_other_text(parsed, page, bounds, &notice_members);
            let fits_band = fits_band || clear_area;
            if !fits_band && !framed {
                // 段の区切りの無いページで横書きに組み直す公告は、その下の同じ欄の公告も組み直させる
                // （欄の上で横書きに組み直すと、下の縦書きのセルが押し下げられ、欄の高さが原本を越える。
                // 官報 1270）。
                if unbanded {
                    reflowed.push(bounds);
                }
                continue;
            }
            chosen.push((bounds, members, fits_band));
        }
        for (bounds, members, fits_band) in chosen {
            // 上に横書きに組み直す公告がある欄（官報 1270）だけ。下にあるとき（官報 0753）は、縦書きの
            // セルの後に組み直した行が続くだけで、欄の高さは原本を越えない。
            if reflowed.iter().any(|other| {
                other.x0 < bounds.x1 - 1.0 && bounds.x0 < other.x1 - 1.0 && other.y0 >= bounds.y1
            }) {
                continue;
            }
            let Some(table) = notice_table(parsed, spacing, page, bounds, members) else {
                continue;
            };
            if fits_band {
                tables.regular.push(table);
            } else {
                tables.framed.push(table);
            }
        }
    }
    tables
}

/// 公告の範囲の中にある 1 字の字片（縦に組んだ「一」が横長の字片になったもの）と縦に長い字片
/// （社名の「Ｓｔｅｐ」。官報 0455）を公告の字に含める。
fn absorb_inner_characters(
    parsed: &ParsedDocument,
    page: usize,
    mut notices: Vec<(ParsedBounds, Vec<usize>)>,
) -> Vec<(ParsedBounds, Vec<usize>)> {
    let taken = notices
        .iter()
        .flat_map(|(_, members)| members.iter().copied())
        .collect::<BTreeSet<_>>();
    for (bounds, members) in &mut notices {
        for (index, text) in parsed.text_elements.iter().enumerate() {
            let t = normalized_bounds(text.bounds);
            if text.page == page
                && !taken.contains(&index)
                && !text.text.trim().is_empty()
                && (text.text.trim().chars().count() == 1 || t.y1 - t.y0 >= t.x1 - t.x0)
                && t.x0 >= bounds.x0
                && t.x1 <= bounds.x1
                && t.y0 >= bounds.y0
                && t.y1 <= bounds.y1
            {
                members.push(index);
            }
        }
        members.sort_unstable();
    }
    notices
}

/// 同じ高さで細い溝を挟んで並ぶ二つの公告（一つの公告が溝で二つに分かれて検出されたもの）を
/// 一つにまとめる。上下の端がそろい、溝の中にほかの字が無く、段の区切りをまたがないときだけ。
fn merge_split_notices(
    parsed: &ParsedDocument,
    page: usize,
    mut notices: Vec<(ParsedBounds, Vec<usize>)>,
    edges: &[f32],
) -> Vec<(ParsedBounds, Vec<usize>)> {
    const SAME_EDGE_PT: f32 = 3.0;
    const MAX_GUTTER_PT: f32 = 20.0;
    const MAX_SIGNATURE_GUTTER_PT: f32 = 30.0;
    loop {
        let pair = (0..notices.len()).find_map(|i| {
            (0..notices.len()).find_map(|j| {
                let (a, b) = (notices[i].0, notices[j].0);
                let same_edges =
                    (a.y0 - b.y0).abs() <= SAME_EDGE_PT && (a.y1 - b.y1).abs() <= SAME_EDGE_PT;
                // 公告の末尾の署名の列（住所・社名・代表者。官報 0455）は本文の列より短く、本文の
                // 列の高さの中に収まり、少し広い溝を挟む。
                let signature = |short: ParsedBounds, long: ParsedBounds| {
                    short.y0 >= long.y0 - SAME_EDGE_PT && short.y1 <= long.y1 + SAME_EDGE_PT
                };
                let gutter = b.x0 - a.x1;
                if i == j
                    || b.x0 < a.x1
                    || !((same_edges && gutter <= MAX_GUTTER_PT)
                        || (gutter <= MAX_SIGNATURE_GUTTER_PT
                            && (signature(a, b) || signature(b, a))))
                    || edges.iter().any(|&edge| edge > a.x0 && edge < b.x1)
                {
                    return None;
                }
                let members = notices[i]
                    .1
                    .iter()
                    .chain(&notices[j].1)
                    .copied()
                    .collect::<BTreeSet<_>>();
                // 溝の中の字。署名の列の末尾の 1 字（官報 0455 の住所の「一」）は公告に含める。
                let mut strays = Vec::new();
                for (index, text) in parsed.text_elements.iter().enumerate() {
                    let t = normalized_bounds(text.bounds);
                    if text.page != page
                        || text.text.trim().is_empty()
                        || members.contains(&index)
                        || t.x1 <= a.x1
                        || t.x0 >= b.x0
                        || t.y1 <= a.y0.max(b.y0)
                        || t.y0 >= a.y1.min(b.y1)
                    {
                        continue;
                    }
                    if !same_edges && text.text.trim().chars().count() == 1 {
                        strays.push(index);
                    } else {
                        return None;
                    }
                }
                Some((i, j, strays))
            })
        });
        let Some((i, j, strays)) = pair else {
            return notices;
        };
        let (right, members) = notices.remove(j);
        let i = if j < i { i - 1 } else { i };
        let left = &mut notices[i];
        left.0 = ParsedBounds {
            x0: left.0.x0.min(right.x0),
            y0: left.0.y0.min(right.y0),
            x1: left.0.x1.max(right.x1),
            y1: left.0.y1.max(right.y1),
        };
        left.1.extend(members);
        left.1.extend(strays);
        left.1.sort_unstable();
        left.1.dedup();
    }
}

/// 範囲のある段（段の区切りの通る高さの中）の字が、すべて縦書きの範囲の字か。段の中で表と
/// 横や上下に並ぶ囲みがあると、段のセルの中の順や高さが原本と合わなくなる。
fn band_of_notices(
    parsed: &ParsedDocument,
    page: usize,
    edges: &[f32],
    extent: Option<(f32, f32)>,
    bounds: ParsedBounds,
    notice_members: &BTreeSet<usize>,
) -> bool {
    let Some((bottom, top)) = extent else {
        return false;
    };
    let centre = (bounds.x0 + bounds.x1) / 2.0;
    let start = edges
        .iter()
        .copied()
        .filter(|&edge| edge <= centre)
        .fold(f32::NEG_INFINITY, f32::max);
    let end = edges
        .iter()
        .copied()
        .filter(|&edge| edge > centre)
        .fold(f32::INFINITY, f32::min);
    !parsed
        .text_elements
        .iter()
        .enumerate()
        .any(|(index, text)| {
            let b = normalized_bounds(text.bounds);
            let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            text.page == page
                && !text.text.trim().is_empty()
                && x > start
                && x < end
                && y > bottom
                && y < top
                && !notice_members.contains(&index)
        })
}

/// 公告の字片が縦書きの字か（一字か、縦に長い字片）。半角の括弧と数字の二字（「（１」）や、
/// 左右の半分を重ねた括弧付きの番号（「(15)」）は、縦書きでもほぼ正方形の 1 字の枠の字片に
/// なる（官報 0695）。
pub(super) fn vertical_fragment(text: &ParsedTextElement) -> bool {
    let b = normalized_bounds(text.bounds);
    text.text.trim().chars().count() < 2
        || b.y1 - b.y0 >= b.x1 - b.x0
        || b.x1 - b.x0 <= SHORT_FRAGMENT_ASPECT * (b.y1 - b.y0)
}

/// ほぼ正方形の字片を縦書きの字とみる、横幅の高さに対する上限。
const SHORT_FRAGMENT_ASPECT: f32 = 1.25;

/// 柱とみる、用紙の高さに対する下端の割合（この高さより上の字）。
const RUNNING_HEAD_RATIO: f32 = 0.93;

/// 公告の範囲（字一つ分の余裕を含む）に、公告の字でない字が無いか。柱は除く。
fn clear_of_other_text(
    parsed: &ParsedDocument,
    page: usize,
    bounds: ParsedBounds,
    notice_members: &BTreeSet<usize>,
) -> bool {
    // 用紙の上端の柱（官報の日付と号数の行）は、すぐ下の公告の字ではない（官報 0197）。
    let running_head = parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page)
        .map(|candidate| parsed_page_display_size_points(candidate).1 * RUNNING_HEAD_RATIO)
        .unwrap_or(f32::INFINITY);
    !parsed
        .text_elements
        .iter()
        .enumerate()
        .any(|(index, text)| {
            let b = normalized_bounds(text.bounds);
            let margin = text.font_size;
            if b.y0 >= running_head {
                return false;
            }
            text.page == page
                && !text.text.trim().is_empty()
                && !notice_members.contains(&index)
                && b.x1 > bounds.x0 - margin
                && b.x0 < bounds.x1 + margin
                && b.y1 > bounds.y0 - margin
                && b.y0 < bounds.y1 + margin
        })
}

/// 範囲の中に収まる罫線（縦書きの表の欄の罫線など）があるか。回した字の表には合わない。
/// 公告の中の罫線とみなす線分の長さの下限（pt）。段の区切りの無いページだけで使う。
const MIN_RULE_PT: f32 = 10.0;

/// 公告の範囲に罫線があるか。段の区切りの無いページ（`unbanded`）では、字の形を線で描いた
/// 細かな線分（官報 1271 の署名の脇の印）を罫線とみなさない。段のあるページでは従来どおり
/// すべての線分を数える（段の中の公告を横書きにそろえる手掛かりになっている。官報 1270）。
fn has_rules_inside(
    parsed: &ParsedDocument,
    page: usize,
    bounds: ParsedBounds,
    unbanded: bool,
) -> bool {
    parsed.graphics.iter().any(|graphic| {
        let g = normalized_bounds(graphic.bounds);
        graphic.page == page
            && !graphic.dashed
            && (!unbanded || (g.x1 - g.x0).max(g.y1 - g.y0) >= MIN_RULE_PT)
            && g.x0 >= bounds.x0 - 1.0
            && g.x1 <= bounds.x1 + 1.0
            && g.y0 >= bounds.y0 - 1.0
            && g.y1 <= bounds.y1 + 1.0
    })
}

/// 範囲の字を回した 1 ページの文書を横書きの本文として組み、縦書きのセルの表にする。
pub(super) fn notice_table(
    parsed: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    bounds: ParsedBounds,
    members: &[usize],
) -> Option<PositionedTable> {
    // 列の長さは字の外接の長さちょうどなので、Word の字の送りの丸めで最後の字が次の列へ
    // 折り返さないよう、字 1 つ分の余裕を足す（範囲の下へ延ばす）。
    let size = members
        .iter()
        .map(|&index| parsed.text_elements[index].font_size)
        .fold(0.0, f32::max);
    // 表が本文から引き取る字は公告の字の範囲だけにする（下へ延ばした分に入る見出しを落とさない）。
    let source_bounds = bounds;
    let bounds = ParsedBounds {
        y0: bounds.y0 - size,
        ..bounds
    };
    let width = bounds.x1 - bounds.x0;
    let width_twips = pdf_points_to_twips(width)?;
    // 文字送りの差で途中の列が折り返すと、後ろの列がセルから切れる。本文を取り込む
    // 範囲は保ち、縦書きセルの行長にさらに一字半の余裕を足す。下（右）や中央に寄せた列の
    // 字下げはセルの行長から測るので、回した範囲のページの幅もセルの行長にする（ページの幅
    // のままだと、下端にそろえた署名の列が一字ほど原本の下端より下へ出る。1164）。
    let height = bounds.y1 - bounds.y0 + size * 1.5;
    let height_twips = pdf_points_to_twips(height)?;
    if width_twips == 0 || height_twips == 0 {
        return None;
    }
    let mut region = ParsedDocument {
        quality: Default::default(),
        path: parsed.path.clone(),
        byte_len: parsed.byte_len,
        header: parsed.header.clone(),
        version: parsed.version.clone(),
        page_count: parsed.page_count,
        pages: vec![ParsedPage {
            page_number: page,
            width: height,
            height: width,
            rotation: 0,
        }],
        text_elements: members
            .iter()
            .map(|&index| {
                let mut text = parsed.text_elements[index].clone();
                text.bounds = vertical_blocks::rotate_into(bounds, text.bounds);
                text.baseline_y = None;
                text
            })
            .collect(),
        graphics: Vec::new(),
        fills: Vec::new(),
        source_diagonals: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    };
    // 字ごとの原点も範囲と一緒に回す（文字片の範囲は字面の範囲で、詰めた約物の位置は字の原点で
    // しか分からない）。
    let spacing = &SourceCharacterSpacing::from_glyph_origins(
        members
            .iter()
            .zip(&region.text_elements)
            .filter_map(|(&index, rotated)| {
                let origins = spacing.glyph_origins(&parsed.text_elements[index])?;
                let rotate = |&(at, origin)| (at, vertical_blocks::rotate_into(bounds, origin));
                Some((rotated, origins.iter().map(rotate).collect()))
            }),
    );
    // 範囲の字も、本文と同じ埋め込みフォントを使う。
    std::mem::swap(&mut parsed.embedded_fonts, &mut region.embedded_fonts);
    let cell = notice_cell(&region, spacing, height);
    std::mem::swap(&mut parsed.embedded_fonts, &mut region.embedded_fonts);
    let cell = cell?;
    let text = region
        .text_elements
        .iter()
        .map(|text| text.text.as_str())
        .collect::<String>();
    let table = Table::without_borders(vec![
        TableRow::new(vec![cell])
            .row_height(height_twips as f32)
            .height_rule(HeightRule::Exact),
    ])
    .set_grid(vec![width_twips])
    .width(width_twips, WidthType::Dxa)
    .layout(TableLayoutType::Fixed)
    .margins(TableCellMargins::new().margin(0, 0, 0, 0));
    Some(PositionedTable {
        page,
        bounds: source_bounds,
        stroke_width: 0.0,
        font_name: None,
        font_embedded: false,
        embedded_face: None,
        font_size: None,
        column_widths_twips: vec![width_twips],
        source_rule_grid: None,
        row_heights_twips: vec![height_twips as f32],
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: None,
        table: OcrTable::new(vec![vec![text]]),
        cell_underlines: Vec::new(),
        cell_alignments: Vec::new(),
        plain_source_grid: false,
        row_heights_are_minimums: false,
        docx_table: None,
        native_cells: Vec::new(),
        source_cell_runs: Vec::new(),
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: Some(Box::new(table)),
    })
}

/// 縦書きの公告のセルを組んだ下端の PDF y 座標。セルの行は原本の字の範囲より字の余裕の分だけ
/// 下へ延びる（[`notice_table`]）。外側の表（[`side_by_side_tables`]）は、子の公告のセルの
/// うち最も低い下端。公告のセルを持たない表は `None`。
pub(super) fn cell_bottom(table: &PositionedTable) -> Option<f32> {
    if table.vertical_notice.is_some() {
        let height: f32 = table.row_heights_twips.iter().sum();
        return Some(normalized_bounds(table.bounds).y1 - height / 20.0);
    }
    table
        .nested_tables
        .iter()
        .filter_map(cell_bottom)
        .reduce(f32::min)
}

/// 表を組んだ下端の PDF y 座標（原本の下端 `bottom` と、公告のセルの下端の低い方）。
pub(super) fn rendered_bottom(table: &PositionedTable, bottom: f32) -> f32 {
    cell_bottom(table).map_or(bottom, |cell| cell.min(bottom))
}

/// 回した範囲の字を横書きの本文として組み、原本の字形の向きに合う縦書きセルに入れる。
fn notice_cell(
    region: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    line_length: f32,
) -> Option<TableCell> {
    let pages = text_lines_with_source_layout(region, &[], true, None, spacing, |_| true);
    let [body] = pages.as_slice() else {
        return None;
    };
    let direction = if region
        .text_elements
        .iter()
        .any(|text| contains_cjk(&text.text))
    {
        // Word のセルでは tbRl の和文は横倒しになり、tbRlV の和文は正立する。
        TextDirectionType::TbRlV
    } else {
        TextDirectionType::TbRl
    };
    let rules = table_rule_topology::PageRules::new(region);
    let BandCell(cell) = add_structured_page_blocks(
        BandCell(
            TableCell::new()
                .vertical_align(VAlignType::Top)
                .text_direction(direction)
                .clear_all_border(),
        ),
        region,
        body,
        &[],
        None,
        StructuredPageSectionRefs {
            band: Some(BandRange {
                x0: 0.0,
                x1: line_length,
                y0: f32::NEG_INFINITY,
                y1: f32::INFINITY,
                left: 0.0,
                flat: false,
            }),
            vertical_notice_cell: true,
            ..Default::default()
        },
        None,
        &mut None,
        false,
        &source_image_rows::Source::new(region),
        &rules,
    )
    .ok()?;
    // セルは段落で終える（表だけのセルは Word が開けない）。
    Some(cell.add_paragraph(page_end::empty_page(None)))
}

/// 原本の同じ縦列で、末尾へ寄せられた断片を別の列として消費しないようにする。
pub(super) fn join_source_columns(
    blocks: &mut [StructuredBlock],
    origin: f32,
    width: f32,
) -> usize {
    let mut count = 0;
    for index in 0..blocks.len() {
        if count > 0 {
            let (before, rest) = blocks.split_at_mut(index);
            let left = &mut before[count - 1];
            let right = &mut rest[0];
            if let Some(position) = shared_column_tab(left, right, origin, width)
                && split_body_row_tabs::merge_positioned_tab(
                    left,
                    right,
                    position,
                    TabValueType::Right,
                )
            {
                continue;
            }
        }
        blocks.swap(count, index);
        count += 1;
    }
    count
}

/// 一列を水平に回した後、同じ上端と文字高の左右断片から末尾の右タブを求める。
fn shared_column_tab(
    leading: &StructuredBlock,
    trailing: &StructuredBlock,
    origin: f32,
    width: f32,
) -> Option<usize> {
    let (
        StructuredBlock::Paragraph { line: leading, .. },
        StructuredBlock::Paragraph { line: trailing, .. },
    ) = (leading, trailing)
    else {
        return None;
    };
    let size = structured_line_max_font_size(leading);
    if !leading.split_from_row
        || !trailing.split_from_row
        || trailing.alignment != ParagraphAlignment::Right
        || (leading.top_y - trailing.top_y).abs() > 0.25
        || (size - structured_line_max_font_size(trailing)).abs() > 0.1
        || trailing.left_x < leading.right_x + size
        || trailing.right_x > width
    {
        return None;
    }
    pdf_points_to_twips(trailing.right_x - origin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    fn text(body: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 左の段に横書きの行、区切りの縦罫線の右の段に縦書きの公告の列を置いたページ。
    fn page_with_notice(extra: Vec<ParsedTextElement>) -> ParsedDocument {
        let mut texts = (0..8)
            .map(|row| {
                let y = 700.0 - 20.0 * row as f32;
                text("第二十期決算公告の要旨", 60.0, y, 200.0, y + 8.0)
            })
            .collect::<Vec<_>>();
        for (column, body) in [
            "左記会社は合併して甲は乙の",
            "権利義務全部を承継して存続",
            "し乙は解散することにしまし",
            "たので公告します。この合併",
            "に対し異議のある債権者は本",
        ]
        .iter()
        .enumerate()
        {
            let x = 520.0 - 12.0 * column as f32;
            texts.push(text(body, x, 600.0, x + 8.0, 704.0));
        }
        texts.extend(extra);
        ParsedDocument {
            quality: Default::default(),
            path: "mixed.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics: vec![ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: 380.0,
                    y0: 100.0,
                    x1: 380.0,
                    y1: 800.0,
                },
                stroke_width: 0.5,
                dashed: false,
            }],
            fills: Vec::new(),
            text_elements: texts,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 段に縦書きの公告だけがあれば、範囲の大きさの縦書きのセルの表にし、右の列から順に組む。
    /// 段の中に横書きの行が並ぶときは、従来どおり組み直しに任せる。
    #[test]
    fn a_band_of_vertical_notices_becomes_a_vertical_cell() {
        let mut parsed = page_with_notice(Vec::new());
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        let [table] = tables.regular.as_slice() else {
            panic!("expected one notice table, got {}", tables.regular.len());
        };
        assert!(tables.framed.is_empty());
        assert!((table.bounds.x0 - 472.0).abs() < 0.01 && (table.bounds.x1 - 528.0).abs() < 0.01);
        let xml = String::from_utf8(table.vertical_notice.as_ref().unwrap().build()).unwrap();
        assert!(
            xml.contains(r#"<w:textDirection w:val="tbRlV" />"#),
            "{xml}"
        );
        // 表が本文から引き取る範囲は公告の字の範囲（104pt）。セルの行長は 1 字分下へ延ばした
        // 112pt に余裕を足したもの（2480 twips）。
        assert!((table.bounds.y1 - table.bounds.y0 - 104.0).abs() < 0.01);
        assert!(xml.contains(r#"<w:trHeight w:val="2480""#), "{xml}");
        let first = xml.find("左記会社は").expect("first column");
        let last = xml.find("に対し異議").expect("last column");
        assert!(first < last, "{xml}");

        let mut parsed = page_with_notice(vec![text("代表取締役", 400.0, 650.0, 480.0, 658.0)]);
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        assert!(tables.regular.is_empty() && tables.framed.is_empty());
    }

    /// 半角に詰めた「）」の後ろに文字抽出が作った半角空白（0084 の「（一〇二） に対して」）は、公告と
    /// 一緒に回した字の原点で見分けて除く。
    #[test]
    fn a_space_generated_at_a_squeezed_mark_is_removed_from_the_notice() {
        let mut parsed = page_with_notice(Vec::new());
        let body = "記の（一〇二） に対して異議";
        let column = parsed.text_elements.last_mut().unwrap();
        column.text = body.into();
        column.font_name = Some("DFHSMinchoRPro6N-W3".into());
        column.bounds.y0 = 604.0;
        // 「）」（7 字目）の後ろだけを半 em 詰め、空白（8 字目）には原点が無い。
        let origins = (0..14u32)
            .filter(|&at| at != 7)
            .map(|at| {
                let y = 704.0 - 8.0 * at as f32 + if at > 7 { 12.0 } else { 0.0 };
                let x = column.bounds.x0 + 4.0;
                (
                    at,
                    ParsedBounds {
                        x0: x,
                        y0: y,
                        x1: x,
                        y1: y,
                    },
                )
            })
            .collect();
        let spacing = SourceCharacterSpacing::from_glyph_origins([(&column.clone(), origins)]);
        let tables = extract(&mut parsed, &spacing, None);
        let xml = String::from_utf8(tables.regular[0].vertical_notice.as_ref().unwrap().build());
        let text = xml
            .unwrap()
            .split('<')
            .filter_map(|tag| tag.strip_prefix("w:t").and_then(|tag| tag.split_once('>')))
            .map(|(_, text)| text.to_string())
            .collect::<String>();
        assert!(text.contains("（一〇二）に対して異議"), "{text}");
    }

    /// 範囲の下端にそろえた列（署名の社名）は、延ばしたセルの行長（124pt）からではなく原本の
    /// 下端から測って右（下）に寄せる。下端の 600pt で終わる列は、セルの頭から 104pt で終わるよう
    /// 右の字下げを 124 − 104 − 半字 = 16pt（320 twips）にする（1164 の「新宿観光株式会社」）。
    #[test]
    fn a_column_aligned_to_the_notice_bottom_ends_at_the_source_bottom() {
        let mut parsed = page_with_notice(vec![text("新宿観光", 460.0, 600.0, 468.0, 632.0)]);
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        let [table] = tables.regular.as_slice() else {
            panic!("expected one notice table, got {}", tables.regular.len());
        };
        let xml = String::from_utf8(table.vertical_notice.as_ref().unwrap().build()).unwrap();
        let name = xml.find("新宿観光").expect("signature column");
        let paragraph = &xml[xml[..name].rfind("<w:pPr>").expect("paragraph")..name];
        assert!(
            paragraph.contains(r#"<w:jc w:val="right" />"#),
            "{paragraph}"
        );
        assert!(paragraph.contains(r#"w:right="320""#), "{paragraph}");
    }

    #[test]
    fn mixed_band_keeps_horizontal_flow_when_one_notice_contains_rules() {
        let mut parsed = page_with_notice(vec![text("第八期決算公告", 400.0, 560.0, 500.0, 568.0)]);
        let lower_notice = parsed.text_elements[8..13]
            .iter()
            .cloned()
            .map(|mut text| {
                text.bounds.y0 -= 170.0;
                text.bounds.y1 -= 170.0;
                text
            })
            .collect::<Vec<_>>();
        parsed.text_elements.extend(lower_notice);
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        assert_eq!(tables.regular.len(), 2);

        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 474.0,
                y0: 460.0,
                x1: 526.0,
                y1: 460.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        assert!(tables.regular.is_empty() && tables.framed.is_empty());
    }

    /// 段の区切りの無いページ（官報 1271 の囲みを並べたページ）では、罫線入りの公告と横に並ぶ
    /// 公告だけを組み直しに任せ、ほかの高さの公告は縦書きのセルにする。
    /// 段の区切りの無いページで、欄の上の公告を横書きに組み直すときは、その下の同じ欄の公告も
    /// 組み直す（官報 1270。縦書きのセルが押し下げられて欄の高さが原本を越える）。
    #[test]
    fn a_reflowed_notice_above_holds_back_the_notice_below() {
        let mut parsed = page_with_notice(Vec::new());
        parsed.graphics.clear();
        let lower = parsed.text_elements[8..13]
            .iter()
            .cloned()
            .map(|mut text| {
                text.bounds.y0 -= 300.0;
                text.bounds.y1 -= 300.0;
                text
            })
            .collect::<Vec<_>>();
        parsed.text_elements.extend(lower);
        let tables = extract(
            &mut parsed.clone(),
            &SourceCharacterSpacing::default(),
            None,
        );
        assert_eq!(tables.regular.len(), 2);
        // 上の公告のすぐ脇に横書きの行があり、上の公告は組み直す。
        parsed
            .text_elements
            .push(text("代表", 531.0, 650.0, 547.0, 658.0));
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        assert!(tables.regular.is_empty(), "{}", tables.regular.len());
    }

    #[test]
    fn an_unbanded_page_keeps_notices_away_from_a_ruled_pair_vertical() {
        let mut parsed = page_with_notice(Vec::new());
        parsed.graphics.clear();
        let shifted = |dx: f32, dy: f32| {
            parsed.text_elements[8..13]
                .iter()
                .cloned()
                .map(move |mut text| {
                    text.bounds.x0 += dx;
                    text.bounds.x1 += dx;
                    text.bounds.y0 += dy;
                    text.bounds.y1 += dy;
                    text
                })
                .collect::<Vec<_>>()
        };
        let lower = shifted(0.0, -300.0);
        let ruled = shifted(-140.0, -300.0);
        parsed.text_elements.extend(lower);
        parsed.text_elements.extend(ruled);
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 334.0,
                y0: 350.0,
                x1: 386.0,
                y1: 350.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        let tables = extract(&mut parsed, &SourceCharacterSpacing::default(), None);
        let [table] = tables.regular.as_slice() else {
            panic!(
                "expected only the upper notice, got {}",
                tables.regular.len()
            );
        };
        assert!(table.bounds.y0 > 500.0, "{:?}", table.bounds);
    }
}

#[cfg(test)]
mod clear_area_tests {
    use super::*;

    fn text(body: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: body.into(),
            font_name: None,
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds { x0, y0, x1, y1 },
        }
    }

    /// 官報 0953：囲みの中で表の横に置いた縦書きの公告の範囲には、公告の字だけがある。
    /// 範囲の左の表の字は範囲の外なので妨げない。範囲に食い込む字があれば置かない。
    #[test]
    fn a_vertical_notice_needs_its_own_area_clear_of_other_text() {
        let mut parsed = source_grid_selection_tests::source();
        parsed.pages[0].width = 595.;
        parsed.pages[0].height = 842.;
        parsed.text_elements = vec![
            text("合併公告", 520., 300., 528., 400.),
            text("流動資産", 260., 350., 292., 358.),
        ];
        let members = BTreeSet::from([0]);
        let notice = ParsedBounds {
            x0: 387.,
            y0: 260.,
            x1: 540.,
            y1: 420.,
        };
        assert!(clear_of_other_text(&parsed, 0, notice, &members));
        parsed
            .text_elements
            .push(text("代表取締役", 380., 330., 420., 338.));
        assert!(!clear_of_other_text(&parsed, 0, notice, &members));
    }

    /// 官報 0695：縦書きの「（１」はほぼ正方形の字片でも縦書きの字とみる。横に長い見出しは除く。
    #[test]
    fn a_nearly_square_two_character_fragment_counts_as_vertical() {
        assert!(vertical_fragment(&text("（１", 282.7, 661., 291.0, 669.)));
        assert!(!vertical_fragment(&text(
            "決算公告",
            200.,
            661.,
            232.,
            669.
        )));
        assert!(!vertical_fragment(&text("（１", 280., 661., 296., 669.)));
        // 左右の半分を重ねて 1 字の枠に組んだ番号（「(15)」）も同じ 1 字の枠の字片。
        assert!(vertical_fragment(&text("(15)", 282.7, 661., 291.0, 669.)));
    }

    /// 官報 0197：公告のすぐ上の柱（日付と号数の行）は、公告の範囲の字とみなさない。
    #[test]
    fn the_running_head_above_a_vertical_notice_does_not_block_it() {
        let mut parsed = source_grid_selection_tests::source();
        parsed.pages[0].width = 595.;
        parsed.pages[0].height = 842.;
        parsed.text_elements = vec![
            text("一覧", 500., 600., 508., 780.),
            text("令和", 88., 789.5, 106., 798.7),
        ];
        let members = BTreeSet::from([0]);
        let notice = ParsedBounds {
            x0: 45.,
            y0: 445.,
            x1: 548.,
            y1: 781.,
        };
        assert!(clear_of_other_text(&parsed, 0, notice, &members));
        // 柱より下にある本文の字は、従来どおり公告の範囲の字とみる。
        parsed
            .text_elements
            .push(text("本文", 100., 782., 116., 788.));
        assert!(!clear_of_other_text(&parsed, 0, notice, &members));
    }

    /// 官報 1271：段の区切りの無いページでは、署名の脇の印を描いた細かな線分を罫線とみなさない。
    /// 段のあるページでは、従来どおりすべての線分を数える。
    #[test]
    fn tiny_strokes_are_not_rules_on_an_unbanded_page() {
        let mut parsed = source_grid_selection_tests::source();
        let stroke = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.3,
            dashed: false,
        };
        let notice = ParsedBounds {
            x0: 257.,
            y0: 429.,
            x1: 497.,
            y1: 589.,
        };
        parsed.graphics = vec![
            stroke(290., 439., 291., 441.),
            stroke(292., 440., 294., 440.),
        ];
        assert!(!has_rules_inside(&parsed, 0, notice, true));
        assert!(has_rules_inside(&parsed, 0, notice, false));
        parsed.graphics.push(stroke(300., 500., 352., 500.));
        assert!(has_rules_inside(&parsed, 0, notice, true));
    }

    /// 官報 0455：公告の末尾の署名の列（住所・社名）は本文の列より短く、少し広い溝を挟む。溝の
    /// 中の住所の末尾の 1 字と、範囲の中の社名の縦の字片も公告の字にする。
    #[test]
    fn signature_columns_join_their_notice() {
        let mut parsed = source_grid_selection_tests::source();
        parsed.text_elements = vec![
            text("左記会社は合併して", 185., 605., 193., 772.),
            text("株式会社", 156., 650., 164., 750.),
            text("一", 171., 742., 179., 750.),
            text("代表取締役", 52., 661., 60., 746.),
            text("Ｓｔｅｐ", 81., 628., 88., 660.),
        ];
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedBounds { x0, y0, x1, y1 };
        let notices = vec![
            (b(185., 605., 193., 772.), vec![0]),
            (b(111., 650., 164., 750.), vec![1]),
            (b(52., 661., 89., 746.), vec![3]),
        ];
        let merged = merge_split_notices(&parsed, 0, notices, &[]);
        let [(bounds, members)] = merged.as_slice() else {
            panic!("expected one notice, got {}", merged.len());
        };
        assert!((bounds.x0 - 52.).abs() < 0.01 && (bounds.x1 - 193.).abs() < 0.01);
        assert_eq!(members, &[0, 1, 2, 3]);
        let absorbed = absorb_inner_characters(&parsed, 0, merged);
        assert_eq!(absorbed[0].1, [0, 1, 2, 3, 4]);

        // 横書きの行が溝にあれば、署名の列でもまとめない。
        parsed
            .text_elements
            .push(text("流動資産", 166., 700., 182., 708.));
        let notices = vec![
            (b(185., 605., 193., 772.), vec![0]),
            (b(111., 650., 164., 750.), vec![1]),
        ];
        assert_eq!(merge_split_notices(&parsed, 0, notices, &[]).len(), 2);
    }
}
