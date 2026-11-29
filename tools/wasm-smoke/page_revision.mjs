// 固定goldを読み、全実行環境へ同じ本文・原本範囲の監査を適用する。
import path from 'node:path';
import fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {restrictRevisionPairs} from './revision_pairs.mjs';

export async function loadPageRevisionGold(root,ref) {
  const file=path.resolve(root,ref.path);
  if(!file.startsWith(path.resolve(root,'corpus')+path.sep)) throw new Error('Page gold path escapes corpus');
  const bytes=await fs.readFile(file);
  if(createHash('sha256').update(bytes).digest('hex')!==ref.sha256) throw new Error('Page gold SHA mismatch');
  const gold=JSON.parse(bytes);
  for(const key of ['id','old_id','new_id','old_sha256','new_sha256'])
    if(gold[key]!==ref[key]) throw new Error('Page gold registration disagrees with its source identity');
  if(gold.source_review!==undefined) {
    const review=path.resolve(root,gold.source_review);
    if(!review.startsWith(path.resolve(root,'corpus')+path.sep)) throw new Error('Page source review escapes corpus');
    if(createHash('sha256').update(await fs.readFile(review)).digest('hex')!==gold.source_review_sha256)
      throw new Error('Page source review SHA mismatch');
  }
  return gold;
}

// 独立検証器へ渡す原本と差分を組み立てる。
export function pageRevisionInput(gold,diff) {
  return {gold,diff:restrictRevisionPairs(gold,diff)};
}

export function checkPageRevision(root,gold,diff) {
  // 有限の原文範囲監査でも、低速なCIでは30秒を超える。CLI取得と同じ
  // 120秒を認め、gold側の文字数・候補数・計算量上限と正誤判定は保持する。
  const input=JSON.stringify(pageRevisionInput(gold,diff));
  const run=spawnSync('python3',[path.join(root,'tools/audit_page_revision.py'),'--check-json'],
    {input,encoding:'utf8',timeout:120000,maxBuffer:4*1024*1024});
  if(![0,1].includes(run.status)||!run.stdout.trim())
    throw new Error(`Independent page checker failed (${Buffer.byteLength(input)} input bytes): `+
      (run.stderr||String(run.error)).slice(0,2000));
  const result=JSON.parse(run.stdout);
  if(result.passed!==(run.status===0)) throw new Error('Page checker status disagrees with evidence');
  return result;
}
