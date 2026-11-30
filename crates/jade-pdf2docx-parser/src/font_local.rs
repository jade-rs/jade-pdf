//! ページとFormの局所Font対応を容量制限付きmapへ保存する。
use super::{
    DecodeBudget, PageFontResourceDefinition, StreamOffsets, ToUnicodeCMap,
    font_cmap_for_object_number, font_names,
};

/// 1ページで有効なfont resource情報。
#[derive(Debug, Default)]
pub(super) struct Resources {
    /// 同名の別Fontを混同しない、resource固有の生成font選択。
    pub(super) outlines:
        crate::metadata_map::Map<String, std::sync::Arc<super::type1_fonts::Routes>>,
    /// resource名からPDF BaseFont名への対応。
    pub(super) base_fonts: crate::metadata_map::Map<String, String>,
    /// resource名からexternal CMap encoding名への対応。
    pub(super) encodings: crate::metadata_map::Map<String, String>,
    /// resource名からFont object固有ToUnicode CMapへの対応。
    pub(super) cmaps: crate::metadata_map::Map<String, ToUnicodeCMap>,
    /// resource 名から object ごとに共有する encoded glyph 幅への対応。
    pub(super) metrics:
        crate::metadata_map::Map<String, std::sync::Arc<crate::font_widths::Metrics>>,
}

/// 検査済み Font object の共有 map から、局所 resource 名への対応を作る。
#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    decode_budget: &DecodeBudget,
    bytes: &[u8],
    definitions: Vec<PageFontResourceDefinition<'_>>,
    base_fonts: &font_names::Names,
    encodings: &font_names::Names,
    cmaps: &super::font_cmaps::Index,
    stream_offsets: &StreamOffsets,
    metrics_cache: &mut crate::font_metrics_cache::Cache<'_, '_>,
) -> Resources {
    build_with_type3(
        decode_budget,
        bytes,
        definitions,
        base_fonts,
        encodings,
        cmaps,
        stream_offsets,
        metrics_cache,
        None,
    )
}

/// ページ本文の場合だけ、実際のType3手続きを別の疎なmapへ積む。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_with_type3(
    decode_budget: &DecodeBudget,
    bytes: &[u8],
    definitions: Vec<PageFontResourceDefinition<'_>>,
    base_fonts: &font_names::Names,
    encodings: &font_names::Names,
    cmaps: &super::font_cmaps::Index,
    stream_offsets: &StreamOffsets,
    metrics_cache: &mut crate::font_metrics_cache::Cache<'_, '_>,
    mut type3_rules: Option<&mut Option<super::type3_rules::Fonts>>,
) -> Resources {
    let objects = metrics_cache.objects();
    let mut page_resources = Resources::default();
    for definition in definitions {
        if decode_budget.is_stopped() {
            return Default::default();
        }
        let name = &definition.resource_name;
        let dictionary = definition
            .object_number
            .and_then(|n| objects.get(&n).map(|(_, body)| *body))
            .or_else(|| definition.inline_dictionary.map(str::as_bytes));
        if let Some(dictionary) = dictionary {
            if let Some(routes) = super::type1_fonts::for_dictionary(
                decode_budget,
                bytes,
                dictionary,
                objects,
                stream_offsets,
            ) {
                crate::metadata_map::save(
                    decode_budget,
                    &mut page_resources.outlines,
                    name,
                    routes,
                );
            }
            if page_resources
                .metrics
                .prepare(decode_budget, name.as_str())
                .is_none()
            {
                break;
            }
            let metrics = match definition.object_number {
                Some(number) => metrics_cache.get(number),
                None => metrics_cache.read(dictionary),
            };
            if let Some(metrics) = metrics {
                if metrics.is_type3()
                    && let Some(rule_fonts) = type3_rules.as_deref_mut()
                    && let Some(object) = definition.object_number
                    && let Some(font) = super::type3_rules::font(
                        decode_budget,
                        dictionary,
                        object,
                        &mut crate::resource_resolver::ResourceResolver::new(
                            objects,
                            decode_budget,
                        ),
                    )
                {
                    let fonts = rule_fonts.get_or_insert_with(Default::default);
                    crate::metadata_map::save(decode_budget, fonts, name, font);
                }
                crate::metadata_map::save(
                    decode_budget,
                    &mut page_resources.metrics,
                    name,
                    metrics,
                );
            }
        }
        if let Some(font_object) = definition.object_number {
            if let Some(base_font) = base_fonts.get(&font_object)
                && let Some(value) = crate::metadata_map::copy(decode_budget, base_font)
            {
                crate::metadata_map::save(
                    decode_budget,
                    &mut page_resources.base_fonts,
                    name,
                    value,
                );
            }
            if let Some(encoding) = encodings.get(&font_object)
                && let Some(value) = crate::metadata_map::copy(decode_budget, encoding)
            {
                crate::metadata_map::save(
                    decode_budget,
                    &mut page_resources.encodings,
                    name,
                    value,
                );
            }
            if let Some(cmap) = cmaps.get(&font_object) {
                crate::metadata_map::save(
                    decode_budget,
                    &mut page_resources.cmaps,
                    name,
                    cmap.clone(),
                );
            }
            continue;
        }
        let Some(dictionary) = definition.inline_dictionary else {
            continue;
        };
        if let Some(base_font) =
            crate::metadata_names::name(decode_budget, dictionary.as_bytes(), b"BaseFont").or_else(
                || {
                    let mut resolver =
                        crate::resource_resolver::ResourceResolver::new(objects, decode_budget);
                    super::font_display_name(
                        decode_budget,
                        bytes,
                        dictionary.as_bytes(),
                        &mut resolver,
                        stream_offsets,
                    )
                },
            )
        {
            crate::metadata_map::save(
                decode_budget,
                &mut page_resources.base_fonts,
                name,
                base_font,
            );
        }
        if let Some(encoding) =
            crate::metadata_names::name(decode_budget, dictionary.as_bytes(), b"Encoding")
        {
            crate::metadata_map::save(decode_budget, &mut page_resources.encodings, name, encoding);
        }
        let mut resolver = crate::resource_resolver::ResourceResolver::new(objects, decode_budget);
        if let Some(cmap) = crate::type1_font::read(
            decode_budget,
            bytes,
            dictionary.as_bytes(),
            None,
            &mut resolver,
            stream_offsets,
        )
        .map(|mapping| mapping.cmap)
        .or_else(|| {
            super::font_cmaps::reference(objects, dictionary.as_bytes()).and_then(|number| {
                font_cmap_for_object_number(decode_budget, bytes, number, stream_offsets)
            })
        }) && !cmap.is_empty()
        {
            let cmap = super::font_cmaps::with_font_code_space(
                decode_budget,
                cmap,
                dictionary.as_bytes(),
                &mut resolver,
            );
            crate::metadata_map::save(decode_budget, &mut page_resources.cmaps, name, cmap);
        }
    }
    if decode_budget.is_stopped() {
        Default::default()
    } else {
        page_resources
    }
}
