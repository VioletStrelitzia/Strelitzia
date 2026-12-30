// A single locked release image exercises the reference and optimized paths.
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
const binary = 'target/release/examples/structured';
const report = {
    sha256:createHash('sha256').update(fs.readFileSync(binary)).digest('hex'),
    columns:'source_bytes parse_us entries index_bytes peak_rss_kib',
    samples:{},
};
const tasks=['syntax','source','tree','csv','csv-full-edit','csv-local-edit'];
for(let round=0;round<=7;round++) {
    for(const task of (round%2 ? tasks : tasks.toReversed())) {
        const run=spawnSync('/usr/bin/time',['-f','%M',binary,task], {encoding:'utf8'});
        assert.equal(run.status,0,run.stderr);
        const r=run.stdout+" "+run.stderr;
        const values=r.trim().split(/\s+/).map(Number);
        assert(values.length===5 && values.every(Number.isFinite),r);
        if(round) (report.samples[task]??=[]).push(values);
    }
}
for (const task of tasks) {
    const rows = report.samples[task];
    console.log(task,rows[0].map((_,i)=>rows.map(row=>row[i]).sort((a,b)=>a-b)[3]));
}
const dir=fs.mkdtempSync('target/bench-');
fs.writeFileSync(dir+'/data.json',JSON.stringify(report,null,2)+'\n');
console.log(dir);
