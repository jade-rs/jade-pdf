// 各実行環境の出力へ、同じ独立gold検査をJSON経由で適用する。
import path from 'node:path';
import {spawnSync} from 'node:child_process';

// 独立検証の対象から外れると確定したページ対だけを転送前に除く。
export function scalarRevisionInput(gold,output) {
  const {diff}=output;
  if(!Array.isArray(diff.pages)) return {gold,...output};
  const pages=diff.pages.filter(pair=>
    (!Number.isSafeInteger(pair.old_index)||pair.old_index===gold.old_page)&&
    (!Number.isSafeInteger(pair.new_index)||pair.new_index===gold.new_page));
  return {gold,...output,diff:{...diff,pages}};
}

export function checkScalarRevision(root,gold,output,source='scalar') {
  const input=JSON.stringify(scalarRevisionInput(gold,output));
  const run=spawnSync('python3',[path.join(root,'tools/audit_scalar_revision.py'),'--check-json'],
    {input,encoding:'utf8',timeout:30000,maxBuffer:2*1024*1024});
  if(![0,1].includes(run.status)||!run.stdout.trim())
    throw new Error(`Independent ${source} revision checker failed (${Buffer.byteLength(input)} input bytes): `+
      (run.stderr||String(run.error)).slice(0,2000));
  const result=JSON.parse(run.stdout);
  if(result.passed!==(run.status===0)) throw new Error('Revision checker status disagrees with its evidence');
  return result;
}
