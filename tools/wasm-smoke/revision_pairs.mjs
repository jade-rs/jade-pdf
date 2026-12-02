// 独立検証から外れると分かるページ対だけを、転送前に除く。
// 対象ページの重複や不明なページ番号は残し、独立検証へそのまま渡す。
export function restrictRevisionPairs(gold,diff) {
  if(!Array.isArray(diff?.pages)) return diff;
  const pages=diff.pages.filter(pair=>
    (!Number.isSafeInteger(pair?.old_index)||pair.old_index===gold.old_page)&&
    (!Number.isSafeInteger(pair?.new_index)||pair.new_index===gold.new_page));
  return {...diff,pages};
}
