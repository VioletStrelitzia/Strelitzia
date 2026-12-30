// VIOLET_GL=1 VIOLET_CONTINUOUS=1 sh tools/wayland
// Exercise source edits and inline projections. Every saved byte is checked
// separately from timing. The parent and XTest sender share CLOCK_MONOTONIC.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync,spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {memory} from './residency.mjs';

const sender=fileURLToPath(new URL('./type-keys.py',import.meta.url));
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:4000}).trim();
const tail='[区域](https://example.org) **中文** _value_ ' + String.fromCharCode(96)+'code'+String.fromCharCode(96);
// Both note fixtures have eight ASCII characters before the insertion point.
// The source list wraps at the normal window width, even before any edits.
const notes=process.env.VIOLET_CONTINUOUS==='notes';
const fixtures=notes?[
    ['inline.md','Station 参数 $\\sigma$ 的影响：$\\sigma$ **小**，去噪较弱。\n\n'+
        '水平梯度 $G_x$ 和垂直梯度 $G_y$ 决定梯度幅值。\\(a\\) 和 $b$。\n\n'.repeat(100)],
    ['source.md','    - **目的**：'+'使用高斯滤波减少噪声。参数 $\\sigma$ 控制平滑程度。'.repeat(16)+'\n'],
]:[
    ['links.md','Station '+tail+'\n\n'+(tail.repeat(4)+'\n\n').repeat(600)],
    ['source.rs','// line of text\n'+Array.from({length:5000},(_,i)=>
        'pub fn value_'+i+'(n: usize) -> usize { n + '+i+' }\n').join('')],
];

async function inject(sequence,period) {
    const child=spawn('python3',['-B',sender,sequence,String(period)],{stdio:['ignore','pipe','inherit']});
    let raw='';
    child.stdout.on('data',b=>raw+=b);
    assert.equal((await once(child,'close'))[0],0);
    const sent=raw.trim().split('\n').map(BigInt);
    assert.equal(sent.length,sequence.length);
    return sent;
}

const quantile=(v,q)=>v.toSorted((a,b)=>a-b)[Math.ceil(q*v.length)-1];

export async function continuous(root,env,candidates) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    const burst=Number(process.env.VIOLET_BURST_MS||4);
    assert(Number.isInteger(burst) && burst>=1 && burst<=10);
    const id=x('search','--onlyvisible','--name','.*').split('\n').find(id=>
        x('getwindowgeometry',id).includes('1440x960'));
    assert(id,'Missing Weston window');
    const results=[];
    for (const [name,data] of fixtures) for (const [build,binary] of candidates) {
        const dir=fs.mkdtempSync(path.join(root,'typing-'));
        const file=path.join(dir,name);
        fs.writeFileSync(file,data,{flag:'wx'});
        const app=spawn(binary,[file],{env:{...env,GPUI_MEASUREMENTS:'1',XDG_STATE_HOME:dir}});
        const stamps=[];
        let ready=false,adapter,panic=false;
        for (const stream of [app.stdout,app.stderr]) {
            let pending='';
            stream.on('data',chunk=>{
                const at=process.hrtime.bigint();
                const lines=(pending+chunk.toString()).split('\n');
                pending=lines.pop();
                for (const line of lines) {
                    adapter??=line.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
                    if (line.includes('editor ready')) ready=true;
                    if (line.includes('panicked')) panic=true;
                    if (/viewport shaped=[1-9]/.test(line)) stamps.push(at);
                }
            });
        }
        const until=async check=>{
            for(let n=0;n<400;n++) {
                assert(!panic && app.exitCode===null && !app.signalCode);
                if(check()) return;
                await wait(15);
            }
            throw Error('Expected editor state or bytes missing for '+build+' '+name);
        };
        const save=async expected=>{
            const ino=fs.statSync(file).ino;
            x('key','ctrl+s');
            await until(()=>fs.statSync(file).ino!==ino);
            assert.equal(fs.readFileSync(file,'utf8')===expected,true,'Saved sequence mismatch');
            await wait(250);
        };
        try {
            await until(()=>ready && adapter);
            x('windowfocus',id,'mousemove','--window',id,'680','455');
            await wait(640);
            if (notes && name==='source.md') {
                x('key','ctrl+e');
                await wait(260);
            }
            x('key','ctrl+Home','key','--repeat','8','--delay','60','Right');
            await wait(200);
            const before=memory(app.pid);
            const marker='violet'.repeat(10)+'text';
            const load='violetquickbrown'.repeat(32);
            const result={name,build,adapter,start_pss:before.pss,phases:[]};
            for (const [text,period] of [[marker,40],[load,burst]]) {
                for(const insert of [true,false]) {
                    stamps.length=0;
                    const sent=await inject(insert?text:'-'.repeat(text.length),period);
                    await wait(620);
                    const phase={insert,period_ms:period,keys:text.length,callbacks:stamps.length};
                    const expected=insert?data.slice(0,8)+text+data.slice(8):data;
                    if(period===40) {
                        // Keep extra callbacks (e.g. syntax updates) in the
                        // count. Time only the first layout in each interval.
                        let next=0;
                        const first=sent.map((time,i)=>{
                            while(stamps[next]<time)next++;
                            const end=sent[i+1]??(time+40_000_000n);
                            return stamps[next]<end?Number(stamps[next]-time)/1000:null;
                        });
                        phase.missed_intervals=first.filter(x=>x===null).length;
                        if (!phase.missed_intervals) phase.to_viewport_us=first;
                    }
                    await save(expected);
                    phase.exact=true;
                    result.phases.push(phase);
                }
            }
            const after=memory(app.pid);
            result.final_pss=after.pss;
            result.swap_pss=after.swap;
            const lat=result.phases.flatMap(p=>p.to_viewport_us||[]);
            console.log('Continuous',build,name,result.phases.map(p=>p.callbacks).join('/'),
                'verified',result.phases.reduce((s,p)=>s+p.keys,0),'timed',lat.length,
                'median/p99 us',quantile(lat,.5),quantile(lat,.99));
            results.push(result);
        } finally {
            if(app.exitCode===null&&!app.signalCode){const end=once(app,'exit');app.kill();await end;}
        }
    }
    fs.writeFileSync(path.join(root,'continuous.json'),JSON.stringify(results)+'\n');
    console.log('Continuous results',root);
}
