// Usage: node benchmarks/load.mjs OLD_TRACE_AUDIT [NEW_TRACE_AUDIT]
// The Rust probe starts the load timer after process and schema setup.
// Every input is synthetic and belongs to this one benchmark directory.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const [, ,previous,current='target/release/examples/trace_audit']=process.argv;
assert(previous,'Expected previous trace_audit binary');
const binaries=[['baseline',path.resolve(previous)],['current',path.resolve(current)]];
const sha=text=>createHash('sha256').update(text).digest('hex');
const images=Object.fromEntries(binaries.map(([name,file])=>[name,sha(fs.readFileSync(file))]));
const dir=fs.mkdtempSync('target/bench-');
const samples=[];
const fixtures=[];
const MiB=1024*1024;
const repeated=(str,bytes)=>{
    const count=Math.floor(bytes/Buffer.byteLength(str));
    return str.repeat(count)+' '.repeat(bytes-count*Buffer.byteLength(str));
};
const median=a=>a.toSorted((a,b)=>a-b)[a.length>>1];

function run(name,body,records=0) {
    const file=path.resolve(dir,name);
    const bytes=Buffer.byteLength(body),hash=sha(body);
    fs.writeFileSync(file,body,{flag:'wx'});
    fixtures.push({name,bytes,sha256:hash,records});
    for(let round=0;round<=11;round++){
        for(const [build,bin] of round%2 ? binaries : binaries.toReversed()){
            const raw=execFileSync(bin,[file],{encoding:'utf8',timeout:30000});
            const metrics=Object.fromEntries([...raw.matchAll(/(\w+)=(\d+)/g)].map(m=>[m[1],Number(m[2])]));
            assert.equal(metrics.bytes,bytes);
            assert(metrics.load_us>0 && !metrics.load_error && !metrics.paged);
            if(records){
                assert.equal(metrics.records,records);
                assert.equal(metrics.events,records);
                assert.equal(metrics.verified,1);
            }else assert.equal(metrics.unknown,1);
            samples.push({build,name,round,load_us:metrics.load_us,index_us:metrics.index_us??null});
        }
    }
    assert.equal(sha(fs.readFileSync(file)),hash);
    fs.unlinkSync(file);
    for(const [build] of binaries){
        const rows=samples.filter(s=>s.build===build && s.name===name && s.round);
        console.log(name,build,bytes,'load_us',median(rows.map(s=>s.load_us)));
    }
}
run('ascii.txt',repeated('0123456789abcde\n',10*MiB));
run('notes.md',repeated('中文笔记 · 坐标 $P(x,y)$ 和梯度，站点序号 0123 🪶。\r\n',10*MiB));
const pair=message=>JSON.stringify({role:'user',content:'北岸温度'})+'\r\n'+
    JSON.stringify({role:'assistant',content:message})+'\r\n';
run('short.jsonl',pair('当日升温 0.8 °C。').repeat(12000),24000);
run('history.jsonl',pair('采样结果 1.25 °C，已记录。\n'.repeat(85)).repeat(40000),80000);
fs.writeFileSync(path.join(dir,'load.json'),JSON.stringify({images,fixtures,samples})+'\n',{flag:'wx'});
console.log('Read probes',dir);
