//! 後続の文字が元罫線を消さないか、単色font・描画mode・現在色だけで保守的に確認する。
use crate::{
    decode::DecodeBudget, metadata, resource_resolver::ResourceResolver, text_draws::Operand,
};

/// q/Qで復元する、文字の自己着色と描画modeの確認結果。
#[derive(Clone, Copy)]
pub(super) struct State {
    /// 通常の単色fontを一意な所属Resourceから解決できたか。
    monochrome: bool,
    /// 有限な整数で確認したTr。未知のmodeは描画なしと推測しない。
    mode: Option<u8>,
}

impl State {
    /// font未選択と、既定のfill modeから始める。
    pub(super) fn initial() -> Self {
        Self {
            monochrome: false,
            mode: Some(0),
        }
    }

    /// 文字を描く前のTfとTrだけを更新し、未知のfontや引数を引き継がない。
    pub(super) fn apply<'a>(
        &mut self,
        budget: &DecodeBudget,
        resolver: &mut ResourceResolver<'_, 'a>,
        resources: Option<&'a [u8]>,
        word: &[u8],
        operands: &[Operand<'_>],
    ) {
        match (word, operands) {
            (b"Tf", [Operand::Name(name), Operand::Number(size)]) if size.is_finite() => {
                self.monochrome = monochrome(budget, resolver, resources, name).unwrap_or(false);
            }
            (b"Tf", _) => self.monochrome = false,
            (b"Tr", [Operand::Number(mode)])
                if mode.is_finite() && mode.fract() == 0. && (0.0..=7.0).contains(mode) =>
            {
                self.mode = Some(*mode as u8);
            }
            (b"Tr", _) => self.mode = None,
            _ => (),
        }
    }

    /// Type3・未解決fontは外側の黒から推測せず、通常fontの非描画か不透明な黒だけを残す。
    pub(super) fn preserves(self, black_fill: bool, black_stroke: bool) -> bool {
        self.monochrome
            && match self.mode {
                Some(0 | 4) => black_fill,
                Some(1 | 5) => black_stroke,
                Some(2 | 6) => black_fill && black_stroke,
                Some(3 | 7) => true,
                _ => false,
            }
    }
}

/// Type3のCharProcを親文字色だけで黒と扱わず、通常fontの一意なSubtypeだけを認める。
fn monochrome<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<bool> {
    let (fonts, _) = resolver.resolve(metadata::value(resources?, b"Font")?)?;
    if !metadata::dictionary_entries_complete(fonts) {
        return None;
    }
    let mut selected = None;
    for (key, value) in metadata::entries(fonts)? {
        if budget.is_stopped() {
            return None;
        }
        if crate::metadata_names::same_resource_name(key, name) && selected.replace(value).is_some()
        {
            return None;
        }
    }
    let (font, _) = resolver.resolve(selected?)?;
    if !metadata::dictionary_entries_complete(font) || !metadata::has_type(font, b"Font") {
        return None;
    }
    let mut subtype = None;
    for (key, value) in metadata::entries(font)? {
        if budget.is_stopped() {
            return None;
        }
        if crate::syntax::name_is(key, b"Subtype") && subtype.replace(value).is_some() {
            return None;
        }
    }
    let (subtype, _) = resolver.resolve(subtype?)?;
    Some(
        [b"Type0".as_slice(), b"Type1", b"MMType1", b"TrueType"]
            .iter()
            .any(|name| metadata::is_name(subtype, name)),
    )
}
