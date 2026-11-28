import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {checkScalarRevision, scalarRevisionInput} from './scalar_revision.mjs';

const root=fileURLToPath(new URL('../..',import.meta.url));
const focus={x0:10,y0:0,x1:20,y1:10};
const bounds={x0:0,y0:0,x1:30,y1:10};
const gold={old_page:2,new_page:3,old_context:'XAY',new_context:'XBY',old_focus:1,new_focus:1,
  source_cells:{old:focus,new:focus},minimum_horizontal_iou:1};
const layer=text=>[{text,bounds,chars:[{x0:0,x1:10},{x0:10,x1:20},{x0:20,x1:30}]}];
const selected={old_index:2,new_index:3,blocks:[{
  kind:'changed',old_index:1,new_index:1,old_text:'XAY',new_text:'XBY',
  old_bounds:bounds,new_bounds:bounds,segments:[
    {kind:'equal',text:'X'},{kind:'delete',text:'A'},{kind:'insert',text:'B'},{kind:'equal',text:'Y'},
  ],
}]};
const other={old_index:1,new_index:1,blocks:[{old_text:'unused'.repeat(2000)}]};
const differentPair={...selected,new_index:4};
const output={diff:{pages:[other,selected,differentPair],diagnostics:{line_count:2},comparison:{changed:1}},
  old_layer:layer('XAY'),new_layer:layer('XBY')};
const scoped=scalarRevisionInput(gold,output);
assert.deepEqual(scoped,{gold,...output,diff:{...output.diff,pages:[selected]}});
assert.deepEqual(output.diff.pages,[other,selected,differentPair]);

const checkFull=input=>{
  const run=spawnSync('python3',['tools/audit_scalar_revision.py','--check-json'],
    {cwd:root,input:JSON.stringify(input),encoding:'utf8',timeout:10000});
  assert.ok([0,1].includes(run.status),run.stderr||String(run.error));
  return JSON.parse(run.stdout);
};

const pass=checkScalarRevision(root,gold,output);
assert.equal(pass.passed,true);
assert.deepEqual(pass,checkFull({gold,...output}));

const duplicate={...output,diff:{...output.diff,pages:[other,selected,selected]}};
const ambiguous=checkScalarRevision(root,gold,duplicate);
assert.equal(ambiguous.passed,false);
assert.equal(ambiguous.scalar_edit.reason,'Expected a unique page pair');
assert.deepEqual(ambiguous,checkFull({gold,...duplicate}));

const invalidGlyph={...output,new_layer:[{...layer('XBY')[0],
  chars:[{x0:0,x1:10},{x0:20,x1:30},{x0:20,x1:30}]}]};
const rejected=checkScalarRevision(root,gold,invalidGlyph);
assert.equal(rejected.character_cells.new.passed,false);
assert.deepEqual(rejected,checkFull({gold,...invalidGlyph}));
console.log('Scalar revision payload: selected pages, duplicate ownership, and character-cell evidence passed');
