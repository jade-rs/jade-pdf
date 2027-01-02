//! 抽出時の resource 参照解決と共有チェーンの処理量を管理する。
use crate::resource_cache::Cache;
use crate::{metadata, page_attributes::Objects};

/// 有効 object 世代と、解決した値または参照失敗の記録。
struct CacheEntry<'bytes> {
    /// 最新 object index と一致する世代。
    generation: u16,
    /// この走査で直前に記録した object。独立した path 配列を作らない。
    previous: Option<u32>,
    /// 解決結果。走査中と参照失敗は None として循環の再訪を止める。
    resolved: Option<(&'bytes [u8], u32)>,
}

/// 最後に一意性と構文を検証したExtGState辞書。
struct GraphicsState<'bytes> {
    /// 辞書を選択したページのResources。
    resources: &'bytes [u8],
    /// 表に記録された名前。照合時にPDFの名前エスケープを復号する。
    name: &'bytes [u8],
    /// 参照を解決した、構文が完全な辞書。
    dictionary: &'bytes [u8],
}

/// 名前の順に並べた、辞書直下の項目。
type Entries<'bytes> = Vec<(&'bytes [u8], &'bytes [u8])>;

/// 索引を作る辞書の長さの下限。短い辞書は、そのつど走査しても遅くならない。
const MIN_INDEXED_BYTES: usize = 8_192;

/// 不変な object index から resource 値を取り出す解析ローカルの resolver。
pub(crate) struct ResourceResolver<'objects, 'bytes> {
    /// 最新の object 番号・世代と本文。
    objects: &'objects Objects<'bytes>,
    /// 解析全体の容量と停止状態を共有する。
    budget: &'objects crate::decode::DecodeBudget,
    /// 参照済みの有効 object ごとの最終結果。成功も失敗も共有する。
    cache: Cache<CacheEntry<'bytes>>,
    /// 位置と長さごとの、長い辞書の項目の索引。描画のたびに辞書を先頭から読み直さない。
    entries: crate::metadata_map::Map<(usize, usize), Entries<'bytes>>,
    /// 線幅と不透明度が続けて同じ辞書を参照する際に表の再走査を避ける。
    graphics_state: Option<GraphicsState<'bytes>>,
    /// 構文を検証した直近のExtGState表。同じ表の別名を引いても再検証しない。
    validated_state_table: Option<&'bytes [u8]>,
    /// 回帰テストで数えるExtGState表の走査回数。
    #[cfg(test)]
    state_table_scans: usize,
    /// 回帰テストで数えるExtGState表の構文検証回数。
    #[cfg(test)]
    state_table_validations: usize,
    /// 回帰テストで数える実 object lookup の回数。
    #[cfg(test)]
    object_reads: usize,
}

impl<'objects, 'bytes> ResourceResolver<'objects, 'bytes> {
    /// 不変indexが選んだ最新objectの世代を返す。
    pub(crate) fn generation(&self, number: u32) -> Option<u16> {
        self.objects.get(&number).map(|(generation, _)| *generation)
    }

    /// 解析対象の object index を借用して空の参照 cache を作る。
    pub(crate) fn new(
        objects: &'objects Objects<'bytes>,
        budget: &'objects crate::decode::DecodeBudget,
    ) -> Self {
        Self {
            objects,
            budget,
            cache: Cache::default(),
            entries: Default::default(),
            graphics_state: None,
            validated_state_table: None,
            #[cfg(test)]
            state_table_scans: 0,
            #[cfg(test)]
            state_table_validations: 0,
            #[cfg(test)]
            object_reads: 0,
        }
    }

    /// 所属ページと名前が一致する、検証済みのExtGState辞書だけを再利用する。
    pub(crate) fn cached_graphics_state(
        &self,
        resources: &'bytes [u8],
        name: &[u8],
    ) -> Option<&'bytes [u8]> {
        let state = self.graphics_state.as_ref()?;
        (!self.budget.is_stopped()
            && std::ptr::eq(state.resources, resources)
            && crate::metadata_names::same_resource_name(state.name, name))
        .then_some(state.dictionary)
    }

    /// 所属する表で一意に解決したExtGState辞書を返す。
    pub(crate) fn graphics_state(
        &mut self,
        budget: &crate::decode::DecodeBudget,
        resources: &'bytes [u8],
        table: &'bytes [u8],
        name: &[u8],
    ) -> Option<&'bytes [u8]> {
        if budget.is_stopped() {
            return None;
        }
        if let Some(dictionary) = self.cached_graphics_state(resources, name) {
            return Some(dictionary);
        }
        #[cfg(test)]
        {
            self.state_table_scans += 1;
        }
        if self
            .validated_state_table
            .is_none_or(|validated| !std::ptr::eq(validated, table))
        {
            #[cfg(test)]
            {
                self.state_table_validations += 1;
            }
            if !metadata::dictionary_entries_complete(table) {
                return None;
            }
            self.validated_state_table = Some(table);
        }
        let mut selected = None;
        for (key, value) in metadata::entries(table)? {
            if budget.is_stopped() {
                return None;
            }
            if crate::metadata_names::same_resource_name(key, name)
                && selected.replace((key, value)).is_some()
            {
                return None;
            }
        }
        let (name, value) = selected?;
        let (dictionary, _) = self.resolve(value)?;
        if !metadata::dictionary_entries_complete(dictionary) {
            return None;
        }
        self.graphics_state = Some(GraphicsState {
            resources,
            name,
            dictionary,
        });
        Some(dictionary)
    }

    /// 辞書直下で名前が一致する最初の項目の値を返す。長い辞書は、最初の呼び出しで索引を作る。
    pub(crate) fn named(&mut self, dictionary: &'bytes [u8], name: &[u8]) -> Option<&'bytes [u8]> {
        use crate::metadata_names::{name_bytes, same_resource_name, valid_resource_name};
        if dictionary.len() < MIN_INDEXED_BYTES {
            return metadata::entries(dictionary)?
                .find_map(|(key, value)| same_resource_name(key, name).then_some(value));
        }
        if self.budget.is_stopped() || !valid_resource_name(name) {
            return None;
        }
        let key = (dictionary.as_ptr() as usize, dictionary.len());
        if self.entries.get(&key).is_none() {
            let valid = || {
                metadata::entries(dictionary)
                    .into_iter()
                    .flatten()
                    .filter(|(name, _)| valid_resource_name(name))
            };
            let mut entries = self.budget.metadata_vector(valid().count())?;
            entries.extend(valid());
            // 安定な整列なので、重複した名前では先に書かれた項目が前に残る。
            entries.sort_by(|(left, _), (right, _)| name_bytes(left).cmp(name_bytes(right)));
            self.entries.insert(self.budget, key, entries)?;
        }
        let entries = self.entries.get(&key)?;
        let first = entries.partition_point(|(key, _)| name_bytes(key).lt(name_bytes(name)));
        let (key, value) = entries.get(first)?;
        same_resource_name(key, name).then_some(*value)
    }

    /// 最終値と間接 object 番号を返し、共有 prefix と循環を再走査しない。
    pub(crate) fn resolve(
        &mut self,
        mut value: &'bytes [u8],
    ) -> Option<(&'bytes [u8], Option<u32>)> {
        if self.budget.is_stopped() {
            return None;
        }
        let mut final_number = None;
        let mut path = None;
        let result = loop {
            let Some((number, generation)) = metadata::reference_with_generation(value) else {
                break Some((value, final_number));
            };
            if let Some(entry) = self.cache.get(&number) {
                break if entry.generation == generation {
                    entry.resolved.map(|(value, number)| (value, Some(number)))
                } else {
                    None
                };
            }
            #[cfg(test)]
            {
                self.object_reads += 1;
            }
            let Some(&(actual, body)) = self.objects.get(&number) else {
                break None;
            };
            if actual != generation {
                break None;
            }
            // 本文を辿る前に走査中と記録し、同じ object への循環を検出する。
            self.cache.insert(
                self.budget,
                number,
                CacheEntry {
                    generation,
                    previous: path,
                    resolved: None,
                },
            )?;
            path = Some(number);
            value = body;
            final_number = Some(number);
        };
        let resolved = result.and_then(|(value, number)| number.map(|number| (value, number)));
        while let Some(number) = path {
            let entry = self.cache.get_mut(&number)?;
            path = entry.previous.take();
            entry.resolved = resolved;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// 索引を使う長い辞書でも、先頭から探した最初の一致と同じ値を返す。
        #[test]
        fn named_matches_a_scan(
            names in proptest::collection::vec("[AB]{1,2}|#41|#4|A#42", 0..40),
            broken in any::<bool>(),
        ) {
            let objects = Objects::default();
            let budget = crate::decode::DecodeBudget::default();
            let mut resolver = ResourceResolver::new(&objects, &budget);
            let mut table = String::from("<< ");
            for (index, name) in names.iter().enumerate() {
                table += &format!("/{name} {index} 0 R ");
            }
            table += if broken { "/A >> " } else { ">> " };
            table += &" ".repeat(MIN_INDEXED_BYTES);
            for name in ["A", "B", "AB", "#41", "#4", "BB", "#42#41"] {
                let expected = metadata::entries(table.as_bytes()).unwrap().find_map(|(key, value)| {
                    crate::metadata_names::same_resource_name(key, name.as_bytes()).then_some(value)
                });
                prop_assert_eq!(resolver.named(table.as_bytes(), name.as_bytes()), expected);
            }
        }
    }

    /// 同じ表の名前だけを再利用し、別の表や重複名と混同しない。
    #[test]
    fn graphics_state_lookup_is_reused_only_in_its_validated_table() {
        let objects = Objects::from([(1, (0, b"<< /LW 3 >>".as_slice()))]);
        let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
        let first = b"<< /ExtGState << /S 1 0 R >> >>";
        let second = b"<< /ExtGState << /S << /LW 6 >> >> >>";
        let ambiguous = b"<< /ExtGState << /S 1 0 R /#53 << /LW 9 >> >> >>";
        let table = |resources| metadata::value(resources, b"ExtGState").unwrap();
        for name in [b"S".as_slice(), b"#53"] {
            assert_eq!(
                resolver.graphics_state(&budget, first, table(first), name),
                Some(b"<< /LW 3 >>".as_slice())
            );
        }
        assert_eq!(resolver.state_table_scans, 1);
        assert_eq!(
            resolver.cached_graphics_state(first, b"S"),
            Some(b"<< /LW 3 >>".as_slice())
        );
        assert_eq!(resolver.cached_graphics_state(second, b"S"), None);
        assert_eq!(
            resolver.graphics_state(&budget, ambiguous, table(ambiguous), b"S"),
            None
        );
        assert_eq!(
            resolver.graphics_state(&budget, second, table(second), b"S"),
            Some(b"<< /LW 6 >>".as_slice())
        );
        assert_eq!(resolver.state_table_scans, 3);
    }

    /// 同じ表の別の名前を解決しても、表全体の構文検証は初回だけ行う。
    #[test]
    fn graphics_state_table_is_validated_once_for_distinct_names() {
        let objects = Objects::default();
        let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
        let resources = b"<< /ExtGState << /A << /LW 3 >> /B << /LW 6 >> >> >>";
        let table = metadata::value(resources, b"ExtGState").unwrap();
        assert_eq!(
            resolver.graphics_state(&budget, resources, table, b"A"),
            Some(b"<< /LW 3 >>".as_slice())
        );
        assert_eq!(
            resolver.graphics_state(&budget, resources, table, b"B"),
            Some(b"<< /LW 6 >>".as_slice())
        );
        assert_eq!(resolver.state_table_validations, 1);
        assert_eq!(
            resolver.graphics_state(&budget, b"broken", b"<< /A << /LW 9 >> /B >>", b"A"),
            None
        );
        assert_eq!(
            resolver.graphics_state(&budget, resources, table, b"A"),
            Some(b"<< /LW 3 >>".as_slice())
        );
        assert_eq!(resolver.state_table_validations, 2);
    }

    /// cache を使わない有限走査で参照解決の期待値を独立に計算する。
    fn uncached_resolution<'bytes>(
        objects: &Objects<'bytes>,
        mut value: &'bytes [u8],
    ) -> Option<(&'bytes [u8], Option<u32>)> {
        let mut final_number = None;
        for _ in 0..=objects.len() {
            let Some((number, generation)) = metadata::reference_with_generation(value) else {
                return Some((value, final_number));
            };
            let &(actual, body) = objects.get(&number)?;
            if actual != generation {
                return None;
            }
            final_number = Some(number);
            value = body;
        }
        None
    }

    /// 多数の Font が共有する長い Type チェーンは一度だけ走査する。
    #[test]
    fn shared_type_chain_is_read_once() {
        let bodies = (1..=96)
            .map(|number| {
                if number == 96 {
                    "/Font".to_owned()
                } else {
                    format!("{} 0 R", number + 1)
                }
            })
            .collect::<Vec<_>>();
        let objects = bodies
            .iter()
            .enumerate()
            .map(|(index, body)| ((index + 1) as u32, (0, body.as_bytes())))
            .collect::<Objects>();
        let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
        for _ in 0..64 {
            assert_eq!(
                resolver.resolve(b"1 0 R"),
                Some((b"/Font".as_slice(), Some(96)))
            );
        }
        assert!(
            resolver.object_reads <= objects.len(),
            "{} reads for {} objects",
            resolver.object_reads,
            objects.len()
        );
    }

    /// 循環の失敗も共有し、Font ごとに同じ循環を再走査しない。
    #[test]
    fn shared_cycle_is_read_once() {
        let objects = [(1, (0, b"2 0 R".as_slice())), (2, (0, b"1 0 R".as_slice()))]
            .into_iter()
            .collect::<Objects>();
        let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
        for _ in 0..64 {
            assert_eq!(resolver.resolve(b"1 0 R"), None);
        }
        assert!(
            resolver.object_reads <= objects.len(),
            "{} cycle reads",
            resolver.object_reads
        );
    }

    /// 不正世代の失敗は prefix だけへ伝播し、正しい世代の解決を汚染しない。
    #[test]
    fn generation_failure_does_not_poison_valid_target() {
        let objects = [(1, (0, b"2 7 R".as_slice())), (2, (8, b"/Font".as_slice()))]
            .into_iter()
            .collect::<Objects>();
        let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
        for _ in 0..64 {
            assert_eq!(resolver.resolve(b"1 0 R"), None);
        }
        assert_eq!(
            resolver.resolve(b"2 8 R"),
            Some((b"/Font".as_slice(), Some(2)))
        );
        assert_eq!(resolver.resolve(b"2 7 R"), None);
        assert_eq!(
            resolver.resolve(b"2 8 R"),
            Some((b"/Font".as_slice(), Some(2)))
        );
        assert!(
            resolver.object_reads <= 3,
            "{} generation reads",
            resolver.object_reads
        );
    }

    /// 直接値、間接 null、欠落参照と成功 cache の世代照合を保持する。
    #[test]
    fn terminal_values_and_missing_targets_keep_their_identity() {
        let objects = [
            (1, (0, b"null".as_slice())),
            (2, (0, b"3 0 R".as_slice())),
            (3, (0, b"4 0 R".as_slice())),
            (5, (7, b"/Font".as_slice())),
        ]
        .into_iter()
        .collect::<Objects>();
        let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
        assert_eq!(resolver.resolve(b"null"), Some((b"null".as_slice(), None)));
        assert_eq!(
            resolver.resolve(b"1 0 R"),
            Some((b"null".as_slice(), Some(1)))
        );
        assert_eq!(
            resolver.resolve(b"5 7 R"),
            Some((b"/Font".as_slice(), Some(5)))
        );
        assert_eq!(resolver.resolve(b"5 0 R"), None);
        for _ in 0..64 {
            assert_eq!(resolver.resolve(b"2 0 R"), None);
            assert_eq!(resolver.resolve(b"3 0 R"), None);
        }
        assert_eq!(resolver.object_reads, 5);
        assert_eq!(resolver.cache.len(), objects.len());
    }

    /// 参照 cache の容量を確保する前に止め、エラー取得後も直接値を返さない。
    #[test]
    fn denied_reference_storage_stops_before_cache_creation() {
        let objects = Objects::from([(1, (0, b"/Font".as_slice()))]);
        let budget = crate::decode::DecodeBudget::new(&crate::ParseLimits {
            max_total_resource_workspace_bytes: 0,
            ..Default::default()
        });
        let mut resolver = ResourceResolver::new(&objects, &budget);
        assert!(resolver.resolve(b"1 0 R").is_none());
        assert!(resolver.cache.is_empty());
        assert!(
            matches!(budget.check(), Err(crate::ParseError::ResourceLimit {
            resource: "resource workspace bytes", limit: 0, actual
        }) if actual > 0)
        );
        assert!(resolver.resolve(b"/Font").is_none());
    }

    proptest! {
        /// 任意の共有・循環・欠落・世代不一致でも値を保ち、lookup 数を線形に抑える。
        #[test]
        fn graph_results_and_lookup_budget_are_order_independent(
            nodes in prop::collection::vec((any::<u8>(), 0_u16..2, 0_u16..2), 1..80),
            queries in prop::collection::vec((any::<u8>(), 0_u16..2), 0..160),
        ) {
            let count = nodes.len();
            let bodies = nodes.iter().map(|&(edge, _, generation)| {
                let target = usize::from(edge) % (count + 3);
                match target {
                    value if value == count => "/Font".to_owned(),
                    value if value == count + 1 => "null".to_owned(),
                    value => format!("{} {generation} R", value + 1),
                }
            }).collect::<Vec<_>>();
            let objects = bodies.iter().enumerate().map(|(index, body)| {
                ((index + 1) as u32, (nodes[index].1, body.as_bytes()))
            }).collect::<Objects>();
            let queries = queries.iter().map(|&(number, generation)| {
                format!("{} {generation} R", usize::from(number) % (count + 1) + 1)
            }).collect::<Vec<_>>();
            let budget = crate::decode::DecodeBudget::default();
        let mut resolver = ResourceResolver::new(&objects, &budget);
            for query in queries.iter().chain(queries.iter().rev()) {
                prop_assert_eq!(resolver.resolve(query.as_bytes()), uncached_resolution(&objects, query.as_bytes()));
            }
            prop_assert!(resolver.object_reads <= 2 * objects.len() + 2 * queries.len());
            prop_assert!(resolver.cache.len() <= objects.len());
        }
    }
}
