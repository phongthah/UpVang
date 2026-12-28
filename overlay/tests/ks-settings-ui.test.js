const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const code = fs.readFileSync(path.join(__dirname,'../frontend/js/tab_train.js'),'utf8');
let values={}, payload;
global.window=global;
global.document={getElementById:(id)=>({value:values[id]??'',checked:id==='tDropItems'||id==='tKsGearEnabled'})};
global.APP_STATE={snapshot:{accounts:[]},saveSettingsPatch:async(p)=>{payload=p;return true;},dirtyTabs:{}};
vm.runInThisContext(code);
TAB_TRAIN.render=()=>{};
(async()=>{
 values={tDropIds:'0, 225; 32767, 0, -2, 32768, 12foo',tKsWearIds:'0,101,101, 9000',tKsRemoveIds:'101; 201, 202, 0',tKsSkipHp:'50',tPickIds:'77, 0'};
 await TAB_TRAIN.save();
 assert.deepEqual(payload.drop_item_ids,[0,225,32767]);
 assert.deepEqual(payload.ks_wear_ids,[0,101,9000]);
 assert.deepEqual(payload.ks_remove_ids,[201,202]);
 assert.equal(payload.ks_gear_enabled,true); assert.equal(payload.ks_skip_hp_pct,50);
 assert.deepEqual(payload.pick_item_ids,[77]); // old parser kept intact.
 values={}; await TAB_TRAIN.save(); assert.deepEqual(payload.drop_item_ids,[]); assert.deepEqual(payload.ks_wear_ids,[]); assert.deepEqual(payload.ks_remove_ids,[]);
 console.log('PASS: real Train.save(): ID 0, invalid tokens, deduplication, conflict precedence, clear lists, legacy pick parser');
})().catch(e=>{console.error(e);process.exitCode=1});
