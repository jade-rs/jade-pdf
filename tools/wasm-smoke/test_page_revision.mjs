import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {checkPageRevision,pageRevisionInput} from './page_revision.mjs';

const root=fileURLToPath(new URL('../..',import.meta.url));
const gold={kind:'source_regions',old_page:2,new_page:3,scope:'All edits on this page pair',
  edits:[{id:'letter',old:'A',new:'B'}]};
const bounds={x0:0,y0:0,x1:30,y1:10};
const selected={old_index:2,new_index:3,blocks:[{
  kind:'changed',old_index:1,new_index:1,old_text:'X A Y',new_text:'X B Y',
  old_bounds:bounds,new_bounds:bounds,segments:[
    {kind:'equal',text:'X '},{kind:'delete',text:'A'},
    {kind:'insert',text:'B'},{kind:'equal',text:' Y'},
  ],
}]};
const other={old_index:1,new_index:1,blocks:[{old_text:'unused'.repeat(2000)}]};
const differentPair={...selected,new_index:4};
const diff={pages:[other,selected,differentPair],comparison:{changed:1}};

assert.deepEqual(pageRevisionInput(gold,diff),{gold,diff:{...diff,pages:[selected]}});
assert.deepEqual(diff.pages,[other,selected,differentPair]);

function checkFull(diff) {
  const run=spawnSync('python3',['tools/audit_page_revision.py','--check-json'],{
    cwd:root,input:JSON.stringify({gold,diff}),encoding:'utf8',timeout:10000,
  });
  assert.ok([0,1].includes(run.status),run.stderr||String(run.error));
  return JSON.parse(run.stdout);
}

const pass=checkPageRevision(root,gold,diff);
assert.equal(pass.passed,true);
assert.deepEqual(pass,checkFull(diff));

const duplicate={pages:[other,selected,selected]};
assert.deepEqual(pageRevisionInput(gold,duplicate).diff.pages,[selected,selected]);
assert.throws(()=>checkPageRevision(root,gold,duplicate),/Selected page pair is missing or ambiguous/);
assert.throws(()=>checkPageRevision(root,gold,{pages:[other]}),/Selected page pair is missing or ambiguous/);

const differentEdit={...selected,blocks:[{...selected.blocks[0],new_text:'X B Z',segments:[
  {kind:'equal',text:'X '},{kind:'delete',text:'A Y'},{kind:'insert',text:'B Z'},
]}]};
const unexpected={pages:[other,differentEdit]};
const failure=checkPageRevision(root,gold,unexpected);
assert.equal(failure.passed,false);
assert.ok(failure.false_positives>0);
assert.deepEqual(failure,checkFull(unexpected));
console.log('Page revision payload: duplicate pairs and out-of-region edits stay visible');
