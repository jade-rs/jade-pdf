// 各実行環境の出力へ、同じ独立gold検査をJSON経由で適用する。
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {restrictRevisionPairs} from './revision_pairs.mjs';

// 選択ページ対と文字セル証拠を独立検証器へ渡す。
export function scalarRevisionInput(gold,output) {
  return {gold,...output,diff:restrictRevisionPairs(gold,output.diff)};
}

export function checkScalarRevision(root,gold,output,source='scalar') {
  // 低速なmacOS CIでは30秒を超えることがあるため、ページ監査と同じ120秒を認める。
  const input=JSON.stringify(scalarRevisionInput(gold,output));
  const run=spawnSync('python3',[path.join(root,'tools/audit_scalar_revision.py'),'--check-json'],
    {input,encoding:'utf8',timeout:120000,maxBuffer:2*1024*1024});
  if(![0,1].includes(run.status)||!run.stdout.trim())
    throw new Error(`Independent ${source} revision checker failed (${Buffer.byteLength(input)} input bytes): `+
      (run.stderr||String(run.error)).slice(0,2000));
  const result=JSON.parse(run.stdout);
  if(result.passed!==(run.status===0)) throw new Error('Revision checker status disagrees with its evidence');
  return result;
}
