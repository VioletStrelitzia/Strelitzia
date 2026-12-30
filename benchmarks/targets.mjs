// Read the small working-set reports without requiring a graphical host.
// Every measured launch counts, including slow or swapped samples.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {isDeepStrictEqual} from 'node:util';

const files=process.argv.slice(2);
assert(files.length,'Usage: node benchmarks/targets.mjs REPORT.json ...');
const baseline=new Map(), sources=new Set();
let first;
for (const file of files) {
    const report=JSON.parse(fs.readFileSync(file));
    first??=report;
    assert(isDeepStrictEqual(first.images,report.images) && first.adapter===report.adapter,'Mismatched programs or GPU');
    for(const run of report.runs){
        if(!run.columns.includes('ready_ms'))continue;
        assert(!sources.has(run.source),'Duplicate run');
        sources.add(run.source);
        const mode=(run.executable_pages_before===0?'cold-copy':'normal')
            +(run.driver_cache_files?.length?'-fresh-home':run.new_catalog_bytes?.length?'-fresh-fonts':'');
        assert.equal(run.swap_pss_kib?.length,run.samples.length,'Missing swap observations');
        const keys=run.columns.split(' ');
        for(const [i,row] of run.samples.entries()){
            const fields=Object.fromEntries(keys.map((k,j)=>[k,row[j]]));
            for(const k of ['pss_kib','anon_kib','ready_ms','round'])assert(Number.isFinite(fields[k]));
            assert(fields.round>0);
            const group=[mode,fields.task,fields.build].join(' / ');
            if(!baseline.has(group))baseline.set(group,[]);
            baseline.get(group).push({...fields,swap:run.swap_pss_kib[i]});
        }
    }
}
assert(baseline.size,'Missing startup runs');
function summary(values){
    const n=values.length;
    const sorted=values.toSorted((a,b)=>a-b);
    return {median:(sorted[(n-1)>>1]+sorted[n>>1])/2,p90:sorted[Math.ceil(n*.9)-1],
        p95:sorted[Math.ceil(n*.95)-1],max:sorted.at(-1)};
}
for(const [name,samples] of baseline){
    const empty=samples[0].task==='Empty';
    const timings=samples.map(row=>row.ready_ms);
    const pss=samples.map(row=>row.pss_kib/1024);
    const met=timings.filter(t=>t<=(empty?60:70)).length;
    const row={samples:samples.length,time_ms:summary(timings),pss_mib:summary(pss),
        anon_mib:summary(samples.map(row=>row.anon_kib/1024)),met_time:met,
        swapped:samples.filter(row=>row.swap>0).length};
    if(empty){
        row.met_memory=pss.filter(p=>p<=25).length;
        row.met_both=samples.filter(r=>r.pss_kib<=25600 && r.ready_ms<=60).length;
    }
    console.log(name,JSON.stringify(row));
}
