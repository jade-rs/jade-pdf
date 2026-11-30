//! 正式な構造木を有界に辿り、先頭TRの全THをページ内MCIDへ対応させる。
use crate::{decode::DecodeBudget, metadata, metadata_workspace, object_index::Objects};

/// 一つの先頭行と、TH順に確認したページ本文のID。
pub(super) struct Row {
    /// 正式なページ順。
    pub(super) page: usize,
    /// 結合なしのTH順の、一セル一つのMCID。
    pub(super) mcids: Vec<u32>,
    /// TR直下にある、罫線との照合が必要なセル以外の本文ID。
    pub(super) border_mcids: Vec<u32>,
}

/// キー重複を許さず、省略と不正を区別して最外属性を読む。
fn value<'a>(dictionary: &'a [u8], key: &[u8]) -> Option<Option<&'a [u8]>> {
    if !metadata::dictionary_entries_complete(dictionary) {
        return None;
    }
    let mut values =
        metadata::entries(dictionary)?.filter(|(name, _)| crate::syntax::name_is(name, key));
    let result = values.next().map(|(_, value)| value);
    values.next().is_none().then_some(result)
}

/// 有効世代の一つの辞書だけを受け付け、別objectの同番号を流用しない。
fn dictionary<'a>(objects: &Objects<'a>, reference: (u32, u16)) -> Option<&'a [u8]> {
    let &(generation, body) = objects.get(&reference.0)?;
    (generation == reference.1 && metadata::dictionary_entries_complete(body)).then_some(body)
}

/// scalar整数のMCIDだけを読み、負数・参照・余剰tokenを拒否する。
fn integer(bytes: &[u8]) -> Option<u32> {
    let mut lexer = crate::syntax::Lexer { bytes, cursor: 0 };
    let crate::syntax::Token::Word(word) = lexer.next()? else {
        return None;
    };
    let value = u32::try_from(crate::syntax::integer(word)?).ok()?;
    (value <= i32::MAX as u32 && lexer.next().is_none()).then_some(value)
}

/// 配列と単一のKを、共有予算を予約した借用配列へ揃える。
fn children<'a>(budget: &DecodeBudget, bytes: &'a [u8]) -> Option<Vec<&'a [u8]>> {
    if bytes.first().is_some_and(|b| *b == b'[') {
        metadata_workspace::array_values(budget, bytes, 4096).ok()?
    } else {
        let mut values = budget.metadata_vector(1)?;
        values.push(bytes);
        Some(values)
    }
}

/// Pgの省略は親から継承し、明示値は正式なPage辞書の有効世代で検査する。
fn page(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    node: &[u8],
    inherited: Option<usize>,
) -> Option<Option<usize>> {
    let Some(raw) = value(node, b"Pg")? else {
        return Some(inherited);
    };
    let reference = metadata::reference_with_generation(raw)?;
    value(dictionary(objects, reference)?, b"Type")?
        .is_some_and(|v| metadata::is_name(v, b"Page"))
        .then(|| budget.page_number_for_object(reference.0))
        .flatten()
        .map(Some)
}

/// MCRはページ本文だけに限定し、Form/別streamの同じ番号へ対応させない。
fn mcr(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    node: &[u8],
    inherited: Option<usize>,
) -> Option<(usize, u32)> {
    if !value(node, b"Type")?.is_some_and(|v| metadata::is_name(v, b"MCR"))
        || value(node, b"Stm")?.is_some()
        || value(node, b"StmOwn")?.is_some()
    {
        return None;
    }
    Some((
        page(budget, objects, node, inherited)??,
        integer(value(node, b"MCID")??)?,
    ))
}

/// TH内を有界に辿り、一つのページ本文MCIDだけを確認する。
fn cell(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    reference: (u32, u16),
    parent: (u32, u16),
    inherited: Option<usize>,
    depth: usize,
) -> Option<(usize, u32)> {
    if depth > 32 || budget.is_stopped() {
        return None;
    }
    let node = dictionary(objects, reference)?;
    if value(node, b"Type")?.is_some_and(|v| !metadata::is_name(v, b"StructElem"))
        || value(node, b"P")?.and_then(metadata::reference_with_generation) != Some(parent)
        || value(node, b"C")?.is_some()
    {
        return None;
    }
    let inherited = page(budget, objects, node, inherited)?;
    // spanやScopeをclass/属性から推定しない。無属性の単純なTHと子段落に限定する。
    if metadata::value(node, b"S").is_some_and(|v| metadata::is_name(v, b"TH"))
        && value(node, b"A")?.is_some()
    {
        return None;
    }
    let children = children(budget, value(node, b"K")??)?;
    if children.len() != 1 {
        return None;
    }
    let child = children[0];
    if let Some(id) = integer(child) {
        return Some((inherited?, id));
    }
    if let Some(next) = metadata::reference_with_generation(child) {
        let next_node = dictionary(objects, next)?;
        if metadata::has_type(next_node, b"MCR") {
            return mcr(budget, objects, next_node, inherited);
        }
        return cell(budget, objects, next, reference, inherited, depth + 1);
    }
    mcr(budget, objects, child, inherited)
}

/// Tableの最初の直下TRが全て無結合THの場合だけ、候補の一行を読む。
fn header(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    table: (u32, u16),
    node: &[u8],
    inherited: Option<usize>,
) -> Option<Row> {
    let rows = children(budget, value(node, b"K")??)?;
    let first = metadata::reference_with_generation(*rows.first()?)?;
    let row = dictionary(objects, first)?;
    if !metadata::value(row, b"S").is_some_and(|v| metadata::is_name(v, b"TR"))
        || value(row, b"P")?.and_then(metadata::reference_with_generation) != Some(table)
    {
        return None;
    }
    let inherited = page(budget, objects, row, inherited)?;
    let cells = children(budget, value(row, b"K")??)?;
    if !(2..=128).contains(&cells.len()) {
        return None;
    }
    let mut mcids = budget.metadata_vector(cells.len())?;
    let mut border_mcids = Vec::new();
    let mut selected_page = None;
    for raw in cells {
        if let Some(id) = integer(raw) {
            metadata_workspace::try_push(budget, &mut border_mcids, id)?;
            continue;
        }
        let reference = metadata::reference_with_generation(raw)?;
        let node = dictionary(objects, reference)?;
        if !value(node, b"S")?.is_some_and(|v| metadata::is_name(v, b"TH")) {
            return None;
        }
        let (page, id) = cell(budget, objects, reference, first, inherited, 0)?;
        if selected_page.is_some_and(|old| old != page) || mcids.contains(&id) {
            return None;
        }
        selected_page = Some(page);
        mcids.push(id);
    }
    let page = selected_page?;
    if mcids.len() < 2 || !border_mcids.is_empty() && inherited != Some(page) {
        return None;
    }
    Some(Row {
        page,
        mcids,
        border_mcids,
    })
}

/// Rootからの所属・P・循環・MCID所有の重複を全て確認し、無所属のTHを採用しない。
pub(super) fn read(budget: &DecodeBudget, bytes: &[u8], source: &[u8]) -> Option<Vec<Row>> {
    let root = budget.stream_index(bytes)?.root()?;
    let catalog = metadata::objects(source, None)
        .filter(|o| (o.number, o.generation) == root)
        .last()?
        .body;
    if !value(catalog, b"Type")?.is_some_and(|v| metadata::is_name(v, b"Catalog")) {
        return None;
    }
    let tree = value(catalog, b"StructTreeRoot")??;
    let tree = metadata::reference_with_generation(tree)?;
    let objects = crate::object_index::build(budget, source)?;
    let node = dictionary(&objects, tree)?;
    if !value(node, b"Type")?.is_some_and(|v| metadata::is_name(v, b"StructTreeRoot")) {
        return None;
    }
    let mut pending = Vec::new();
    for child in children(budget, value(node, b"K")??)? {
        metadata_workspace::try_push(budget, &mut pending, (child, tree, None, 0usize))?;
    }
    let mut visited = metadata_workspace::Set::default();
    let mut content_ids = metadata_workspace::Set::default();
    let mut output = Vec::new();
    while let Some((raw, parent, inherited, depth)) = pending.pop() {
        if depth > 32 || visited.len() > 4096 || budget.is_stopped() {
            return None;
        }
        if let Some(id) = integer(raw) {
            if !content_ids.insert(budget, (inherited?, id)).ok()? {
                return None;
            }
            continue;
        }
        let (node, reference) = if let Some(reference) = metadata::reference_with_generation(raw) {
            if !visited.insert(budget, reference).ok()? {
                return None;
            }
            (dictionary(&objects, reference)?, Some(reference))
        } else {
            (raw, None)
        };
        if metadata::has_type(node, b"MCR") {
            let id = mcr(budget, &objects, node, inherited)?;
            if !content_ids.insert(budget, id).ok()? {
                return None;
            }
            continue;
        }
        let reference = reference?;
        if value(node, b"Type")?.is_some_and(|v| !metadata::is_name(v, b"StructElem"))
            || value(node, b"P")?.and_then(metadata::reference_with_generation) != Some(parent)
        {
            return None;
        }
        let inherited = page(budget, &objects, node, inherited)?;
        if value(node, b"S")?.is_some_and(|v| metadata::is_name(v, b"Table"))
            && let Some(row) = header(budget, &objects, reference, node, inherited)
        {
            metadata_workspace::try_push(budget, &mut output, row)?;
        }
        if let Some(raw) = value(node, b"K")? {
            for child in children(budget, raw)? {
                if pending.len() >= 4096 {
                    return None;
                }
                metadata_workspace::try_push(
                    budget,
                    &mut pending,
                    (child, reference, inherited, depth + 1),
                )?;
            }
        }
    }
    Some(output)
}
