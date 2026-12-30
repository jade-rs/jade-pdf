//! 横書きのページの中の縦書きの公告（決算公告の囲みの横の合併公告など）を、読む順の横の行に
//! 組み直す。
//!
//! ページ全体が縦書きなら [`vertical_pages::rotate`] がページを回す。横書きのページに縦書きの
//! 公告が混ざると、縦の字の列が同じ高さの横の行として読まれ、列をまたいで字が混ざる。縦の字の
//! 列が集まった範囲（横の字の無い範囲）だけを、その範囲の中で回す（右の列から上の行に、列の
//! 上の字から行の左に置く）。範囲の外接矩形は変えないので、ほかの字や表とは重ならない。

use super::*;

/// 縦の字の列とみなす文字片の縦横比。
const ASPECT: f32 = 1.5;
/// 同じ公告の隣の列とみなす列の間の空き（字の大きさに対する比）。
const COLUMN_GAP_RATIO: f32 = 1.5;
/// 組み直す範囲の縦の字の列の数と字数の下限。
const MIN_COLUMNS: usize = 3;
const MIN_CHARS: usize = 20;
/// 組み直した範囲の区切りを置く、範囲の端からの間隔（pt）。
const BLOCK_MARGIN_PT: f32 = 1.0;
/// 範囲の中にあれば組み直さない、横の字の文字片の字数。
const HORIZONTAL_CHARS: usize = 3;

fn chars(text: &ParsedTextElement) -> usize {
    text.text.chars().filter(|ch| !ch.is_whitespace()).count()
}

/// 横書きのページ（ページ全体を回さないページ）の縦書きの範囲を組み直す。
pub(super) fn transpose(parsed: &mut ParsedDocument) {
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !vertical_pages::is_vertical(page))
        .map(|page| page.page_number)
        .collect::<Vec<_>>();
    for page in pages {
        for block in merged(as_one_table(parsed, page, blocks(parsed, page))) {
            transpose_block(parsed, &block);
            if block.drop_rules {
                let b = block.bounds;
                parsed.graphics.retain(|graphic| {
                    let g = normalized_bounds(graphic.bounds);
                    // 範囲の外まで伸びる罫線は、隣の本文やページの区切りにも使われる。
                    graphic.page != page
                        || g.x0 < b.x0 - 1.0
                        || g.x1 > b.x1 + 1.0
                        || g.y0 < b.y0 - 1.0
                        || g.y1 > b.y1 + 1.0
                });
            }
            add_separators(parsed, page, block.bounds);
        }
    }
}

/// 縦書きの範囲の左右に区切りの破線を置く（隣の範囲の同じ高さの行と混ぜない）。
pub(super) fn add_separators(parsed: &mut ParsedDocument, page: usize, bounds: ParsedBounds) {
    for x in [bounds.x0 - BLOCK_MARGIN_PT, bounds.x1 + BLOCK_MARGIN_PT] {
        parsed.graphics.push(ParsedGraphicElement {
            page,
            bounds: ParsedBounds {
                x0: x,
                y0: bounds.y0,
                x1: x,
                y1: bounds.y1,
            },
            stroke_width: 0.5,
            dashed: true,
        });
    }
}

/// 横書きのページの、範囲の中に罫線の無い縦書きの範囲と、その範囲に中心のある文字片の番号。
pub(super) fn notices(parsed: &ParsedDocument, page: usize) -> Vec<(ParsedBounds, Vec<usize>)> {
    merged(as_one_table(parsed, page, blocks(parsed, page)))
        .into_iter()
        .filter(|block| !block.ruled)
        .map(|block| (block.bounds, block.members))
        .collect()
}

/// 縦書きの範囲の中の要素を、原本の中にある縦書きの範囲の右上を原点として 90 度回す（右の列ほど
/// 上の行、列の上の字ほど行の左）。
pub(super) fn rotate_into(bounds: ParsedBounds, text: ParsedBounds) -> ParsedBounds {
    let f = normalized_bounds(text);
    ParsedBounds {
        x0: bounds.y1 - f.y1,
        x1: bounds.y1 - f.y0,
        y0: f.x0 - bounds.x0,
        y1: f.x1 - bounds.x0,
    }
}

/// 縦の字の列が集まった範囲と、その範囲に中心のある文字片の番号。
struct Block {
    bounds: ParsedBounds,
    members: Vec<usize>,
    /// 回した字に合わなくなる範囲の中の線（縦罫線で区切った縦書きの表の欄の罫線、外字を描いた
    /// 線）を除くか。
    drop_rules: bool,
    /// 範囲の中に罫線（字の大きさより長い線）があるか。
    ruled: bool,
}

fn blocks(parsed: &ParsedDocument, page: usize) -> Vec<Block> {
    let columns = parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| text.page == page && chars(text) >= 2)
        .filter(|(_, text)| {
            let b = normalized_bounds(text.bounds);
            b.y1 - b.y0 >= ASPECT * (b.x1 - b.x0)
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    // 隣り合い、高さの重なる縦の列をまとめる。
    let mut group = (0..columns.len()).collect::<Vec<_>>();
    fn root(group: &mut [usize], index: usize) -> usize {
        let mut index = index;
        while group[index] != index {
            group[index] = group[group[index]];
            index = group[index];
        }
        index
    }
    for a in 0..columns.len() {
        for b in a + 1..columns.len() {
            let (ta, tb) = (
                &parsed.text_elements[columns[a]],
                &parsed.text_elements[columns[b]],
            );
            let (ba, bb) = (normalized_bounds(ta.bounds), normalized_bounds(tb.bounds));
            let size = ta.font_size.max(tb.font_size).max(1.0);
            let gap = (bb.x0 - ba.x1).max(ba.x0 - bb.x1);
            if gap <= COLUMN_GAP_RATIO * size && ba.y0 < bb.y1 && bb.y0 < ba.y1 {
                let (ra, rb) = (root(&mut group, a), root(&mut group, b));
                group[ra] = rb;
            }
        }
    }
    let mut clusters = BTreeMap::<usize, Vec<usize>>::new();
    for (index, column) in columns.iter().enumerate() {
        let r = root(&mut group, index);
        clusters.entry(r).or_default().push(*column);
    }
    let mut out = Vec::new();
    for members in with_signature_columns(parsed, clusters.into_values().collect()) {
        let bounds = members
            .iter()
            .map(|&index| normalized_bounds(parsed.text_elements[index].bounds))
            .reduce(|a, b| ParsedBounds {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            });
        let Some(bounds) = bounds else { continue };
        let inside = parsed
            .text_elements
            .iter()
            .enumerate()
            .filter(|(_, text)| text.page == page && chars(text) > 0)
            .filter(|(_, text)| {
                let b = normalized_bounds(text.bounds);
                let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
                x > bounds.x0 && x < bounds.x1 && y > bounds.y0 && y < bounds.y1
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        // 範囲の中に横の字の文字片（横書きの行）があれば、縦書きだけの範囲ではない。
        let horizontal = inside.iter().any(|&index| {
            let text = &parsed.text_elements[index];
            let b = normalized_bounds(text.bounds);
            chars(text) >= HORIZONTAL_CHARS && b.x1 - b.x0 >= ASPECT * (b.y1 - b.y0)
        });
        if !horizontal {
            out.push(Block {
                bounds,
                members: inside,
                drop_rules: false,
                ruled: false,
            });
        }
    }
    out
}

/// 範囲とみなす数の列と字のある集まりを返す。足りない集まり（公告の最後の地付きの署名の列。
/// 右の列が天付きの短い行で、どの列とも高さが重ならないもの。官報 1278）は、すぐ右か左にあり、
/// 高さがその範囲に収まる集まりに入れる。
fn with_signature_columns(parsed: &ParsedDocument, clusters: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
    let extent = |members: &[usize]| {
        members
            .iter()
            .map(|&index| normalized_bounds(parsed.text_elements[index].bounds))
            .reduce(|a, b| ParsedBounds {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            })
    };
    let size = |members: &[usize]| {
        members
            .iter()
            .map(|&index| parsed.text_elements[index].font_size)
            .fold(1.0_f32, f32::max)
    };
    let (mut kept, short): (Vec<_>, Vec<_>) = clusters.into_iter().partition(|members| {
        members.len() >= MIN_COLUMNS
            && members
                .iter()
                .map(|&index| chars(&parsed.text_elements[index]))
                .sum::<usize>()
                >= MIN_CHARS
    });
    let bounds = kept
        .iter()
        .map(|members| extent(members))
        .collect::<Vec<_>>();
    for members in short {
        let Some(b) = extent(&members) else { continue };
        // 署名は社名の列と代表者の列の 2 列以上。1 列の字片（隣の公告の列の下に離れた署名の
        // 名前。官報 0457・0259）は、横の公告の字ではない。
        if !spans_two_columns(parsed, &members) {
            continue;
        }
        let reach = COLUMN_GAP_RATIO * size(&members);
        let beside = bounds.iter().position(|other| {
            other.is_some_and(|o| {
                (o.x0 - b.x1).max(b.x0 - o.x1) <= reach
                    && b.y0 >= o.y0 - BLOCK_MARGIN_PT
                    && b.y1 <= o.y1 + BLOCK_MARGIN_PT
            })
        });
        if let Some(target) = beside {
            kept[target].extend(members);
        }
    }
    joined_signatures(parsed, kept, extent, size)
}

/// すぐ右の集まりの高さに収まる集まりを、右の集まりに入れる。
///
/// 公告の終わりの署名（（甲）の代表者から（乙）の住所・社名・代表者まで）は、右の列が天付きの
/// 短い行だと、どの列とも高さが重ならず、範囲とみなす数の列と字のある別の集まりになる（官報
/// 0457）。別々に組み直すと、狭い範囲で行が折り返して右の本文と混ざる。間に縦の罫線があれば
/// 別の公告。
fn joined_signatures(
    parsed: &ParsedDocument,
    mut clusters: Vec<Vec<usize>>,
    extent: impl Fn(&[usize]) -> Option<ParsedBounds>,
    size: impl Fn(&[usize]) -> f32,
) -> Vec<Vec<usize>> {
    let continues = |left: &[usize], right: &[usize]| {
        let (Some(l), Some(r)) = (extent(left), extent(right)) else {
            return false;
        };
        let page = parsed.text_elements[left[0]].page;
        let divided = || {
            parsed
                .graphics
                .iter()
                .filter(|graphic| graphic.page == page)
                .map(|graphic| normalized_bounds(graphic.bounds))
                .any(|rule| {
                    rule.x1 - rule.x0 < 1.0
                        && rule.x0 > l.x1 - BLOCK_MARGIN_PT
                        && rule.x1 < r.x0 + BLOCK_MARGIN_PT
                        && rule.y0 < l.y1
                        && rule.y1 > l.y0
                })
        };
        l.x1 <= r.x0
            && r.x0 - l.x1 <= COLUMN_GAP_RATIO * size(left)
            && l.y0 >= r.y0 - BLOCK_MARGIN_PT
            && l.y1 <= r.y1 + BLOCK_MARGIN_PT
            && !divided()
    };
    let mut index = 0;
    while index < clusters.len() {
        let target = (0..clusters.len())
            .find(|&other| other != index && continues(&clusters[index], &clusters[other]));
        if let Some(target) = target {
            let members = clusters.remove(index);
            clusters[if target > index { target - 1 } else { target }].extend(members);
            index = 0;
        } else {
            index += 1;
        }
    }
    clusters
}

/// 集まりの字片が横に重ならない 2 つ以上の列にあるか。
fn spans_two_columns(parsed: &ParsedDocument, members: &[usize]) -> bool {
    let bounds = members
        .iter()
        .map(|&index| normalized_bounds(parsed.text_elements[index].bounds))
        .collect::<Vec<_>>();
    bounds
        .iter()
        .any(|a| bounds.iter().any(|b| b.x0 >= a.x1 || a.x0 >= b.x1))
}

/// 縦書きの表（項目ごとの列の欄に縦の字を組んだもの）は、欄ごとの字の集まりが細切れに見つかる。
/// 集まりが [`MIN_TABLE_BLOCKS`] 個以上あり、それらを囲む範囲に横書きの字が無く、罫線が無いか
/// 項目の間を区切る縦罫線ばかりのとき（欄の罫線を背景の画像に描いた表、縦罫線で区切った表）は、範囲の
/// 字をまとめて一つの集まりにする（項目の列が一つの行になる）。細切れのまま回すと、隣の項目の
/// 字が同じ行に混ざる。
fn as_one_table(parsed: &ParsedDocument, page: usize, blocks: Vec<Block>) -> Vec<Block> {
    if blocks.len() < MIN_TABLE_BLOCKS {
        return blocks;
    }
    // 表の欄の集まりは隣どうしが接している（欄の間の罫線の幅ほどの空き）。離れて並ぶ別々の公告
    // （横に並べたもの、縦に重ねたもの）を一つの範囲にしない。
    if !touching(&blocks) {
        return blocks;
    }
    let Some(bounds) = blocks
        .iter()
        .map(|block| block.bounds)
        .reduce(|a, b| ParsedBounds {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        })
    else {
        return blocks;
    };
    // 範囲を、範囲に接する縦の字の列（字数の少ない欄の列）まで広げる。
    let bounds = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && chars(text) >= 2)
        .map(|text| normalized_bounds(text.bounds))
        .filter(|b| {
            b.y1 - b.y0 >= ASPECT * (b.x1 - b.x0)
                && b.x0 >= bounds.x0 - TABLE_REACH_PT
                && b.x1 <= bounds.x1 + TABLE_REACH_PT
                && b.y0 >= bounds.y0 - TABLE_REACH_PT
                && b.y1 <= bounds.y1 + TABLE_REACH_PT
        })
        .fold(bounds, |a, b| ParsedBounds {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        });
    let inside = parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| text.page == page && chars(text) > 0)
        .filter(|(_, text)| {
            let b = normalized_bounds(text.bounds);
            let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            x > bounds.x0 && x < bounds.x1 && y > bounds.y0 && y < bounds.y1
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let horizontal = inside.iter().any(|&index| {
        let text = &parsed.text_elements[index];
        let b = normalized_bounds(text.bounds);
        chars(text) >= HORIZONTAL_CHARS && b.x1 - b.x0 >= ASPECT * (b.y1 - b.y0)
    });
    // 罫線のある範囲は、項目の間を縦罫線で区切った表（縦罫線が横罫線より十分多い）だけ。
    // 囲んだ公告を縦に重ねた範囲（枠の横罫線が多い）や、横書きの表の囲みにかかる範囲はまとめない。
    let overlaps = |b: &ParsedBounds| {
        b.x0 < bounds.x1 - 1.0
            && b.x1 > bounds.x0 + 1.0
            && b.y0 < bounds.y1 - 1.0
            && b.y1 > bounds.y0 + 1.0
    };
    // 字形を線で描いた外字の線（官報 0239 の一覧の 1 字が 1 字の枠の中の数十本の線）は罫線では
    // ない。罫線は範囲の字の大きさより長い。
    let mut sizes = inside
        .iter()
        .map(|&index| parsed.text_elements[index].font_size)
        .collect::<Vec<_>>();
    sizes.sort_by(f32::total_cmp);
    let em = sizes.get(sizes.len() / 2).copied().unwrap_or(0.0);
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(overlaps)
        .filter(|b| (b.x1 - b.x0).max(b.y1 - b.y0) > em)
        .collect::<Vec<_>>();
    let vertical_rules = rules.iter().filter(|b| b.x1 - b.x0 < 1.0).count();
    let gridded = vertical_rules >= MIN_TABLE_VERTICAL_RULES
        && vertical_rules >= 2 * (rules.len() - vertical_rules);
    let boxed = upright_boxes(parsed, page).iter().any(overlaps);
    // 表は欄の帯の高さの範囲に収まる（ページの上下にわたる範囲は、縦に重ねた公告）。
    let page_height = parsed
        .pages
        .iter()
        .find(|p| p.page_number == page)
        .map_or(f32::INFINITY, |p| parsed_page_display_size_points(p).1);
    let ruled = boxed
        || (!rules.is_empty() && !gridded)
        || bounds.y1 - bounds.y0 > MAX_TABLE_HEIGHT_RATIO * page_height;
    if horizontal || ruled {
        return blocks;
    }
    let drawn = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .any(|b| overlaps(&b));
    vec![Block {
        bounds,
        members: inside,
        drop_rules: drawn,
        ruled: !rules.is_empty(),
    }]
}

/// どの集まりも、ほかの集まりと [`TABLE_BLOCK_GAP_PT`] 以内でつながり、全体が一つにつながるか。
fn touching(blocks: &[Block]) -> bool {
    let near = |a: &ParsedBounds, b: &ParsedBounds| {
        let dx = (a.x0 - b.x1).max(b.x0 - a.x1).max(0.0);
        let dy = (a.y0 - b.y1).max(b.y0 - a.y1).max(0.0);
        dx <= TABLE_BLOCK_GAP_PT && dy <= TABLE_BLOCK_GAP_PT
    };
    let mut reached = vec![false; blocks.len()];
    let mut stack = vec![0];
    reached[0] = true;
    while let Some(index) = stack.pop() {
        for other in 0..blocks.len() {
            if !reached[other] && near(&blocks[index].bounds, &blocks[other].bounds) {
                reached[other] = true;
                stack.push(other);
            }
        }
    }
    reached.iter().all(|&r| r)
}

/// 表の欄の集まりどうしを、接しているとみなす空きの上限（pt）。
const TABLE_BLOCK_GAP_PT: f32 = 70.0;

/// 縦書きの表とみなす、字の集まりの数の下限と、表の範囲に加える縦の字の列の距離（pt）。
const MIN_TABLE_BLOCKS: usize = 4;
const TABLE_REACH_PT: f32 = 60.0;
/// 縦書きの表とみなす範囲の高さの、ページの高さに対する上限。
const MAX_TABLE_HEIGHT_RATIO: f32 = 0.6;
/// 項目の間を縦罫線で区切った表とみなす、範囲の中の縦罫線の本数の下限。
const MIN_TABLE_VERTICAL_RULES: usize = 10;

/// 範囲の中の文字片を、範囲の外接矩形の中で回す（右の列を上の行に、列の上端を行の左端に）。
/// ほかの縦の字の列の集まりの範囲に収まる集まりは、その集まりに入れる（字は一度だけ組み直す）。
/// 列の下の端の字（住所の番地、署名）だけが外の集まりの中に別の集まりを作り、外の集まりで組み直
/// した字をその範囲の中でもう一度組み直すと、行が小さな範囲へ縮んで隣の表に重なる。一部だけ
/// 重なる集まり（隣り合う別の公告）はまとめない。
fn merged(mut blocks: Vec<Block>) -> Vec<Block> {
    let inside = |inner: &ParsedBounds, outer: &ParsedBounds| {
        inner.x0 >= outer.x0 && inner.x1 <= outer.x1 && inner.y0 >= outer.y0 && inner.y1 <= outer.y1
    };
    let mut index = 0;
    while index < blocks.len() {
        let outer = (0..blocks.len())
            .find(|&other| other != index && inside(&blocks[index].bounds, &blocks[other].bounds));
        if let Some(outer) = outer {
            let absorbed = blocks.remove(index);
            let outer = if outer > index { outer - 1 } else { outer };
            for member in absorbed.members {
                if !blocks[outer].members.contains(&member) {
                    blocks[outer].members.push(member);
                }
            }
        } else {
            index += 1;
        }
    }
    blocks
}

fn transpose_block(parsed: &mut ParsedDocument, block: &Block) {
    let b = block.bounds;
    let (width, height) = (b.x1 - b.x0, b.y1 - b.y0);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let (sx, sy) = (width / height, height / width);
    for &index in &block.members {
        let text = &mut parsed.text_elements[index];
        let f = normalized_bounds(text.bounds);
        text.bounds = ParsedBounds {
            x0: b.x0 + (b.y1 - f.y1) * sx,
            x1: b.x0 + (b.y1 - f.y0) * sx,
            y0: b.y0 + (f.x0 - b.x0) * sy,
            y1: b.y0 + (f.x1 - b.x0) * sy,
        };
        text.baseline_y = None;
    }
}

/// 囲みとみなす長方形の大きさの下限（pt）。
const MIN_BOX_SIDE: f32 = 40.0;
/// 囲みの中の横書きの字数の下限。
const MIN_BOX_CHARS: usize = 30;
/// 長方形の辺の端を同じ角とみなす差（pt）。
const BOX_CORNER_PT: f32 = 1.0;

/// 原本の直交する罫線で閉じた長方形を返す。
pub(super) fn closed_boxes(parsed: &ParsedDocument, page: usize) -> Vec<ParsedBounds> {
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .collect::<Vec<_>>();
    let near = |a: f32, b: f32| (a - b).abs() <= BOX_CORNER_PT;
    let verticals = rules
        .iter()
        .filter(|b| b.x1 - b.x0 < 0.01 && b.y1 - b.y0 >= MIN_BOX_SIDE)
        .collect::<Vec<_>>();
    let horizontals = rules
        .iter()
        .filter(|b| b.y1 - b.y0 < 0.01 && b.x1 - b.x0 >= MIN_BOX_SIDE)
        .collect::<Vec<_>>();
    let mut boxes = Vec::new();
    for left in &verticals {
        for right in &verticals {
            if right.x0 - left.x0 < MIN_BOX_SIDE
                || !near(left.y0, right.y0)
                || !near(left.y1, right.y1)
            {
                continue;
            }
            let side = |y: f32| {
                horizontals.iter().any(|h| {
                    near(h.y0, y)
                        && h.x0 <= left.x0 + BOX_CORNER_PT
                        && h.x1 >= right.x0 - BOX_CORNER_PT
                })
            };
            if side(left.y0) && side(left.y1) {
                boxes.push(ParsedBounds {
                    x0: left.x0,
                    y0: left.y0,
                    x1: right.x0,
                    y1: left.y1,
                });
            }
        }
    }
    boxes
}

/// 回す前のページで、横書きの字が収まる閉じた長方形（いちばん外側のもの）を返す。
pub(super) fn upright_boxes(parsed: &ParsedDocument, page: usize) -> Vec<ParsedBounds> {
    let boxes = closed_boxes(parsed, page);
    let inside = |outer: &ParsedBounds, b: &ParsedBounds| {
        let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        x > outer.x0 && x < outer.x1 && y > outer.y0 && y < outer.y1
    };
    let horizontal_box = |bounds: &ParsedBounds| {
        let (mut horizontal, mut vertical) = (0usize, 0usize);
        for text in parsed.text_elements.iter().filter(|text| text.page == page) {
            let b = normalized_bounds(text.bounds);
            let count = chars(text);
            if count < 2 || !inside(bounds, &b) {
                continue;
            }
            if b.x1 - b.x0 >= ASPECT * (b.y1 - b.y0) {
                horizontal += count;
            } else if b.y1 - b.y0 >= ASPECT * (b.x1 - b.x0) {
                vertical += count;
            }
        }
        horizontal >= MIN_BOX_CHARS && vertical * 10 <= horizontal
    };
    let candidates = boxes
        .into_iter()
        .filter(|bounds| horizontal_box(bounds))
        .collect::<Vec<_>>();
    let contains = |outer: &ParsedBounds, inner: &ParsedBounds| {
        outer.x0 <= inner.x0 + BOX_CORNER_PT
            && outer.y0 <= inner.y0 + BOX_CORNER_PT
            && outer.x1 >= inner.x1 - BOX_CORNER_PT
            && outer.y1 >= inner.y1 - BOX_CORNER_PT
            && outer != inner
    };
    candidates
        .iter()
        .filter(|bounds| !candidates.iter().any(|other| contains(other, bounds)))
        .copied()
        .collect()
}

/// 囲みの中の要素をページから外している間の、ページ番号の置き場。
fn hidden(page: usize) -> usize {
    usize::MAX - page
}

/// 囲みの中の字・罫線・塗りを、ページを回す間だけページから外す（回さず、回した後の
/// 字の結合や段の検出にも入れない）。
pub(super) fn hide_upright(parsed: &mut ParsedDocument, page: usize, boxes: &[ParsedBounds]) {
    let within = |b: ParsedBounds| {
        boxes.iter().any(|outer| {
            let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            x >= outer.x0 - BOX_CORNER_PT
                && x <= outer.x1 + BOX_CORNER_PT
                && y >= outer.y0 - BOX_CORNER_PT
                && y <= outer.y1 + BOX_CORNER_PT
        })
    };
    for text in parsed
        .text_elements
        .iter_mut()
        .filter(|text| text.page == page)
    {
        if within(normalized_bounds(text.bounds)) {
            text.page = hidden(page);
        }
    }
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == page)
    {
        if within(normalized_bounds(graphic.bounds)) {
            graphic.page = hidden(page);
        }
    }
    for fill in parsed.fills.iter_mut().filter(|fill| fill.page == page) {
        if within(normalized_bounds(fill.bounds)) {
            fill.page = hidden(page);
        }
    }
}

/// 外していた囲みの中身をページへ戻し、囲みが回した座標で占める範囲に、回す前の向きのまま
/// 縮尺して置く。
pub(super) fn restore_upright(
    parsed: &mut ParsedDocument,
    page: usize,
    boxes: &[ParsedBounds],
    rotated: impl Fn(ParsedBounds) -> ParsedBounds,
) {
    let place = |b: ParsedBounds| {
        let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        let from = boxes
            .iter()
            .find(|outer| {
                x >= outer.x0 - BOX_CORNER_PT
                    && x <= outer.x1 + BOX_CORNER_PT
                    && y >= outer.y0 - BOX_CORNER_PT
                    && y <= outer.y1 + BOX_CORNER_PT
            })
            .copied()?;
        let to = normalized_bounds(rotated(from));
        let (kx, ky) = (
            (to.x1 - to.x0) / (from.x1 - from.x0),
            (to.y1 - to.y0) / (from.y1 - from.y0),
        );
        Some((from, to, kx, ky))
    };
    let map = |b: ParsedBounds, (from, to, kx, ky): (ParsedBounds, ParsedBounds, f32, f32)| {
        ParsedBounds {
            x0: to.x0 + (b.x0 - from.x0) * kx,
            x1: to.x0 + (b.x1 - from.x0) * kx,
            y0: to.y0 + (b.y0 - from.y0) * ky,
            y1: to.y0 + (b.y1 - from.y0) * ky,
        }
    };
    for text in parsed
        .text_elements
        .iter_mut()
        .filter(|text| text.page == hidden(page))
    {
        let b = normalized_bounds(text.bounds);
        text.page = page;
        if let Some(scale) = place(b) {
            text.bounds = map(b, scale);
            // 字の大きさの違う文字片（数字と桁区切り）を同じ行にまとめる基線も同じく置く。
            text.baseline_y = text
                .baseline_y
                .map(|y| scale.1.y0 + (y - scale.0.y0) * scale.3);
        }
    }
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == hidden(page))
    {
        let b = normalized_bounds(graphic.bounds);
        graphic.page = page;
        if let Some(scale) = place(b) {
            graphic.bounds = map(b, scale);
        }
    }
    for fill in parsed
        .fills
        .iter_mut()
        .filter(|fill| fill.page == hidden(page))
    {
        let b = normalized_bounds(fill.bounds);
        fill.page = page;
        if let Some(scale) = place(b) {
            fill.bounds = map(b, scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "mixed.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 罫線の無い縦書きの表（欄ごとに字の集まりが細切れになるもの）は、表全体で回して、項目の
    /// 列を一つの行にする（官報 0197 の登録の一覧）。隣の項目の字は別の行。
    #[test]
    fn a_ruleless_vertical_table_turns_each_entry_into_one_line() {
        let mut texts = Vec::new();
        // 4 項目（右から）、各項目に 4 つの欄の帯、各欄は 2 列。
        for entry in 0..4 {
            let x = 500.0 - 22.0 * entry as f32;
            for (band, (y0, y1)) in [
                (740.0, 780.0),
                (680.0, 730.0),
                (620.0, 670.0),
                (560.0, 610.0),
            ]
            .into_iter()
            .enumerate()
            {
                texts.push(text(&format!("項目{entry}欄{band}右"), x, y0, x + 8.0, y1));
                texts.push(text(
                    &format!("項目{entry}欄{band}左"),
                    x - 10.0,
                    y0,
                    x - 2.0,
                    y1,
                ));
            }
        }
        let mut parsed = document(texts);
        let found = blocks(&parsed, 0);
        assert!(found.len() >= MIN_TABLE_BLOCKS, "{}", found.len());
        transpose(&mut parsed);
        let centre = |body: &str| {
            let text = parsed
                .text_elements
                .iter()
                .find(|t| t.text == body)
                .unwrap();
            let b = normalized_bounds(text.bounds);
            (b.y0 + b.y1) / 2.0
        };
        // 同じ項目の右の列は、欄が違っても同じ高さの行。
        let first = centre("項目0欄0右");
        for band in 1..4 {
            assert!((centre(&format!("項目0欄{band}右")) - first).abs() < 1.0);
        }
        // 隣の項目は別の行。
        assert!((centre("項目1欄0右") - first).abs() > 8.0);
    }

    /// 一覧の中の外字を線で描いた字（官報 0239 の 1 字、字の枠の中の短い縦線）は罫線ではない。
    /// 一覧は罫線の無い縦書きの範囲として縦書きのセルにでき、組み直すときは線を除く。
    #[test]
    fn strokes_of_a_drawn_character_are_not_rules_of_a_vertical_table() {
        let mut texts = Vec::new();
        for entry in 0..4 {
            let x = 500.0 - 22.0 * entry as f32;
            for (y0, y1) in [
                (740.0, 780.0),
                (680.0, 730.0),
                (620.0, 670.0),
                (560.0, 610.0),
            ] {
                texts.push(text("項目の右の本文", x, y0, x + 8.0, y1));
                texts.push(text("項目の左の本文", x - 10.0, y0, x - 2.0, y1));
            }
        }
        let mut parsed = document(texts);
        let strokes: Vec<_> = (0..12)
            .map(|index| ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: 470.0 + index as f32 * 0.5,
                    y0: 606.0,
                    x1: 470.0 + index as f32 * 0.5,
                    y1: 611.0,
                },
                stroke_width: 0.04,
                dashed: false,
            })
            .collect();
        parsed.graphics.clone_from(&strokes);
        assert_eq!(notices(&parsed, 0).len(), 1);
        transpose(&mut parsed);
        assert!(
            strokes
                .iter()
                .all(|stroke| !parsed.graphics.contains(stroke))
        );
    }

    /// 縦書きの表を横に組み直すとき、横切る紙面全体の罫線は残す。
    #[test]
    fn transposing_a_ruled_table_preserves_a_rule_crossing_the_page() {
        let mut texts = Vec::new();
        for entry in 0..4 {
            let x = 500.0 - 22.0 * entry as f32;
            for (y0, y1) in [
                (740.0, 780.0),
                (680.0, 730.0),
                (620.0, 670.0),
                (560.0, 610.0),
            ] {
                texts.push(text("項目の右の本文", x, y0, x + 8.0, y1));
                texts.push(text("項目の左の本文", x - 10.0, y0, x - 2.0, y1));
            }
        }
        let mut parsed = document(texts);
        let grid: Vec<_> = (0..12)
            .map(|index| {
                let x = 427.0 + index as f32 * 6.0;
                ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        y0: 570.0,
                        x1: x,
                        y1: 770.0,
                    },
                    stroke_width: 0.36,
                    dashed: false,
                }
            })
            .collect();
        let crossing = ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 65.0,
                y0: 674.0,
                x1: 550.0,
                y1: 674.0,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        parsed.graphics.clone_from(&grid);
        parsed.graphics.push(crossing.clone());
        assert!(as_one_table(&parsed, 0, blocks(&parsed, 0))[0].drop_rules);
        transpose(&mut parsed);
        assert!(
            parsed.graphics.contains(&crossing),
            "a page-wide rule was discarded"
        );
        assert!(grid.iter().all(|rule| !parsed.graphics.contains(rule)));
    }

    #[test]
    fn four_separate_vertical_notices_keep_their_own_bounds() {
        for stacked in [false, true] {
            let bounds_of_notice = |notice: usize| {
                if stacked {
                    (30.0, 90.0 + notice as f32 * 180.0)
                } else {
                    (30.0 + notice as f32 * 140.0, 500.0)
                }
            };
            let title = text("横書きの題字", 40.0, 790.0, 400.0, 805.0);
            let mut texts = vec![title];
            for notice in 0..4 {
                let (left, bottom) = bounds_of_notice(notice);
                for column in 0..4 {
                    let x = left + column as f32 * 14.0;
                    texts.push(text(
                        &format!("公告{notice}第{column}列本文"),
                        x,
                        bottom,
                        x + 8.0,
                        bottom + 100.0,
                    ));
                }
            }
            let mut parsed = document(texts);
            assert_eq!(blocks(&parsed, 0).len(), 4);
            transpose(&mut parsed);
            for (notice, entries) in parsed.text_elements[1..].chunks_exact(4).enumerate() {
                let (left, bottom) = bounds_of_notice(notice);
                for entry in entries {
                    let bounds = normalized_bounds(entry.bounds);
                    assert!(bounds.x0 >= left && bounds.x1 <= left + 50.0, "{bounds:?}");
                    assert!(
                        bounds.y0 >= bottom && bounds.y1 <= bottom + 100.0,
                        "{bounds:?}"
                    );
                }
            }
            assert_eq!(parsed.graphics.len(), 8);
        }
    }

    /// 横書きのページの縦の字の列は、右の列が上の行になるよう範囲の中で組み直す。横の行は
    /// そのまま。
    #[test]
    fn vertical_columns_on_a_horizontal_page_become_rows() {
        let mut parsed = document(vec![
            text("左記会社は合併して", 500.0, 600.0, 508.0, 672.0),
            text("を承継して存続し乙", 488.0, 600.0, 496.0, 672.0),
            text("この合併に対し異議", 476.0, 600.0, 484.0, 672.0),
            text("第 20 期決算公告", 60.0, 700.0, 160.0, 708.0),
        ]);
        transpose(&mut parsed);
        let top = |index: usize| normalized_bounds(parsed.text_elements[index].bounds).y1;
        let left = |index: usize| normalized_bounds(parsed.text_elements[index].bounds).x0;
        // 右の列ほど上の行、どの行も範囲の左端から始まる。
        assert!(top(0) > top(1) && top(1) > top(2));
        assert!((left(0) - left(1)).abs() < 0.01 && (left(0) - 476.0).abs() < 0.01);
        // 範囲の外の横書きの行は動かない。
        assert_eq!(parsed.text_elements[3].bounds.x0, 60.0);
    }

    /// 公告の最後の列が地付きの署名の列（官報 1278 の合併公告の「（乙）株式会社ＧＤＳ」と
    /// 「代表取締役 鈴木 涼太」）で、その右の列が天付きの短い住所の続き（「山丸竹ビル六Ｆ」）の
    /// とき、署名の列はどの列とも高さが重ならない。署名の列だけでは範囲の字数に届かないが、
    /// 公告の高さの中で公告のすぐ左にあるので、公告の範囲に入れる。
    #[test]
    fn bottom_aligned_signature_columns_join_the_notice_beside_them() {
        let mut texts = vec![
            text(
                "東京都渋谷区代々木三丁目四六番一六",
                295.1,
                69.8,
                302.8,
                204.7,
            ),
            text("号小野木ビル六〇七", 283.5, 133.9, 291.2, 204.6),
            text("（甲）株式会社ＧＯＯＤＬ", 271.9, 94.0, 279.7, 183.3),
            text("代表取締役", 260.3, 117.4, 267.9, 156.7),
            text(
                "東京都港区南青山三丁目一番三六号青",
                248.7,
                69.4,
                256.4,
                204.7,
            ),
            text("山丸竹ビル六Ｆ", 237.1, 150.0, 244.8, 204.6),
        ];
        let signature = texts.len();
        texts.extend([
            text("（乙）株式会社ＧＤＳ", 225.6, 70.0, 233.4, 143.3),
            text("代表取締役", 214.0, 117.4, 221.7, 156.7),
            text("鈴木", 214.0, 93.5, 221.6, 108.7),
            text("涼太", 214.0, 69.5, 221.7, 84.7),
        ]);
        let parsed = document(texts);
        let blocks = blocks(&parsed, 0);
        assert_eq!(blocks.len(), 1);
        assert!((blocks[0].bounds.x0 - 214.0).abs() < 0.01);
        assert!((signature..signature + 4).all(|index| blocks[0].members.contains(&index)));
    }

    /// 右の列が天付きの短い行（「グス」）で、高さの重ならない署名の列（（甲）の「代表取締役
    /// 山崎 陽子」から（乙）の代表者まで）は、列と字の数が足りても、右の公告の続き（官報
    /// 0457 の吸収分割公告）。間に縦の罫線があれば別の公告。
    #[test]
    fn signature_columns_continue_the_notice_on_their_right() {
        let mut parsed = document(vec![
            text(
                "（甲）株式会社オハヨホールディン",
                325.7,
                245.8,
                333.6,
                375.3,
            ),
            text("グス", 312.1, 341.8, 319.9, 356.8),
            text(
                "東京都千代田区丸の内一丁目一番一号",
                339.4,
                245.8,
                347.2,
                388.5,
            ),
            text("令和八年九月二十九日", 353.0, 300.0, 360.7, 388.5),
            text("代表取締役", 298.5, 293.4, 306.1, 332.7),
            text("山崎", 298.5, 269.4, 306.1, 284.6),
            text("陽子", 298.5, 245.4, 306.1, 260.5),
            text("岡山市中区神下五六五番地", 284.8, 293.7, 292.5, 388.5),
            text("（乙）リンク＆リンケ", 271.2, 293.5, 278.8, 367.3),
            text("代表取締役", 257.5, 293.4, 265.2, 332.7),
        ]);
        let found = blocks(&parsed, 0);
        assert_eq!(found.len(), 1);
        assert!((0..10).all(|index| found[0].members.contains(&index)));
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 309.0,
                y0: 240.0,
                x1: 309.0,
                y1: 400.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        assert_eq!(blocks(&parsed, 0).len(), 2);
    }

    /// 縦書きのページの横書きの字の囲みを見つけ、縦の字の多い囲みは見つけない。
    #[test]
    fn horizontal_boxes_on_a_vertical_page_are_found() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let frame = |x0: f32, y0: f32, x1: f32, y1: f32| {
            vec![
                rule(x0, y0, x0, y1),
                rule(x1, y0, x1, y1),
                rule(x0, y0, x1, y0),
                rule(x0, y1, x1, y1),
            ]
        };
        let mut parsed = document(vec![
            text("第 20 期決算公告", 70.0, 260.0, 150.0, 268.0),
            text("東京都練馬区羽沢二丁目", 70.0, 248.0, 170.0, 256.0),
            text("貸借対照表の要旨", 70.0, 236.0, 140.0, 244.0),
            text("流動資産", 80.0, 220.0, 112.0, 228.0),
            text("解散公告当法人は令和八年", 400.0, 500.0, 408.0, 600.0),
            text("八月二十五日に解散した", 388.0, 500.0, 396.0, 600.0),
        ]);
        parsed.graphics = frame(60.0, 200.0, 200.0, 280.0);
        parsed.graphics.extend(frame(380.0, 490.0, 420.0, 610.0));
        let boxes = upright_boxes(&parsed, 0);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0].x0, 60.0);
    }

    /// ほかの集まりに収まる集まりは、その集まりに入れて字を一度だけ組み直す。一部だけ重なる
    /// 集まり（隣の公告）はまとめない。
    #[test]
    fn a_block_inside_another_is_absorbed_but_overlapping_blocks_stay_apart() {
        let block = |x0: f32, y0: f32, x1: f32, y1: f32, members: Vec<usize>| Block {
            bounds: ParsedBounds { x0, y0, x1, y1 },
            members,
            drop_rules: false,
            ruled: false,
        };
        let blocks = merged(vec![
            block(384.0, 613.0, 540.0, 772.0, vec![0, 1, 2]),
            block(384.0, 621.0, 447.0, 660.0, vec![2, 3]),
            block(500.0, 400.0, 600.0, 620.0, vec![4]),
        ]);
        let members = blocks
            .iter()
            .map(|block| block.members.clone())
            .collect::<Vec<_>>();
        assert_eq!(members, [vec![0, 1, 2, 3], vec![4]]);
    }
}
