// Compare the exact same synthetic fixtures, alternating process order.
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import assert from 'node:assert/strict';
const builds={current:process.argv[3]||'target/release/examples/trace_paths'};
if(process.argv[2]) builds.baseline=process.argv[2];
const images=Object.fromEntries(Object.entries(builds).map(([k,file])=>[k,
    {bytes:fs.statSync(file).size,sha256:createHash('sha256').update(fs.readFileSync(file)).digest('hex')}]));
const report={images,columns:'format turns build round bytes parse_us events index_bytes preview_1000_us peak_rss_kib',samples:[]};
const tasks=process.env.VIOLET_TRACE_EDIT?['refresh','edit']:['jsonl','json'];
for(const format of tasks) for(let round=0;round<=7;round++) {
    const runs=Object.entries(builds);
    for(const [name,bin] of round%2?runs:runs.reverse()){
        const trial=spawnSync('/usr/bin/time',['-f','%M',bin,format,'10000'],{encoding:'utf8'});
        assert.equal(trial.status,0,trial.stderr);
        const values=(trial.stdout+' '+trial.stderr).trim().split(/\s+/).map(Number);
        assert(values.length===6 && values.every(Number.isFinite));
        assert.equal(values[2],format==='json'?20000:40000);
        if(round)report.samples.push([format,10000,name,round,...values]);
    }
}
const dir=fs.mkdtempSync('target/bench-');
fs.writeFileSync(dir+'/trace-paths.json',JSON.stringify(report,null,2)+'\n');
for(const rows of Map.groupBy(report.samples,r=>r[0]+' '+r[2]).values()){
    console.log(rows[0][0],rows[0][2],rows[0].slice(4).map((_,j)=>rows.map(r=>r[4+j]).sort((a,b)=>a-b)[3]));
}
console.log('Trajectory probes',dir);
