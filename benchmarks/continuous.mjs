// VIOLET_GL=1 VIOLET_CONTINUOUS=1 sh tools/wayland
// VIOLET_CONTINUOUS=rust-cache with VIOLET_COMPARE measures the Rust fixture
// with the older build and both cache settings of the new build.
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
import {dispatchUs,phases,traceUs} from './input-stages.mjs';

const sender=fileURLToPath(new URL('./type-keys.py',import.meta.url));
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:4000}).trim();
const tail='[区域](https://example.org) **中文** _value_ ' + String.fromCharCode(96)+'code'+String.fromCharCode(96);
// Both note fixtures have eight ASCII characters before the insertion point.
// The source list wraps at the normal window width, even before any edits.
// Separate diagnostic. The scheduler can place the UI thread on different
// core classes across successive windows. Never change the normal workload.
const stages=process.env.VIOLET_INPUT_STAGES==='1';
const varied=process.env.VIOLET_CONTINUOUS==='mixed-wrapped';
const wrapped=varied || process.env.VIOLET_CONTINUOUS==='wrapped';
const notes=wrapped || process.env.VIOLET_CONTINUOUS==='notes';
const cpu=wrapped && process.env.VIOLET_UI_CPU;
if (cpu) assert.match(cpu,/^[0-9]+$/);
function lastCpu(pid) {
    // /proc stat field 39. Read after the callback timestamp, not before it.
    const stat=fs.readFileSync(`/proc/${pid}/stat`,'utf8').split(') ').at(-1).split(' ');
    const id=Number(stat[36]);
    assert(Number.isInteger(id) && id>=0);
    return id;
}
const rustCache=process.env.VIOLET_CONTINUOUS==='rust-cache';
const wrappedText=varied?
    ('边缘检测可以先对输入图像做高斯平滑，再计算每个位置的水平和垂直梯度。比较相邻像素并消除多余的局部响应，'+
     '最后沿着八个方向追踪轮廓。表中数值由采集时间和测量条件决定，分别标注单位、日期与来源，'+
     '以便在另一台机器上独立复核。选择适当的范围，改变阈值并观察细节。').repeat(4)
    :'使用高斯滤波减少噪声。参数 $\\sigma$ 控制平滑程度。'.repeat(16);
const fixtures=notes?[
    ['inline.md','Station 参数 $\\sigma$ 的影响：$\\sigma$ **小**，去噪较弱。\n\n'+
        '水平梯度 $G_x$ 和垂直梯度 $G_y$ 决定梯度幅值。\\(a\\) 和 $b$。\n\n'.repeat(100)],
    ['source.md','    - **目的**：'+wrappedText+'\n'],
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
    const times=raw.trim().split('\n');
    const sent=times.map(t=>BigInt(t.split(' ')[0]));
    const wall=stages?times.map(t=>BigInt(t.split(' ')[1])):[];
    assert.equal(sent.length,sequence.length);
    return {sent,wall};
}

const quantile=(v,q)=>v.toSorted((a,b)=>a-b)[Math.ceil(q*v.length)-1];

function trials(candidates) {
    if (!rustCache) return candidates.map(([build,binary])=>({build,binary}));
    const {baseline,current}=Object.fromEntries(candidates);
    assert(baseline && current,'Rust cache comparison needs VIOLET_COMPARE');
    // Each variant occupies each position twice. Keep the binary name in
    // sync with images.json, including when just changing the environment.
    const variants=[
        {build:'baseline',binary:baseline,variant:'baseline'},
        {build:'current',binary:current,variant:'current'},
        {build:'current',binary:current,variant:'uncached'},
    ];
    const orders=[[0,1,2],[2,1,0],[1,2,0],[0,2,1],[2,0,1],[1,0,2]];
    return orders.flatMap((order,round)=>order.map(i=>({...variants[i],round})));
}

export async function continuous(root,env,candidates) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    if(stages) assert(wrapped && env.WAYLAND_DISPLAY==='violet-test' && !env.DISPLAY,
        'Protocol timing requires synthetic wrapped input inside private Weston');
    const compareOffsets=process.env.VIOLET_OFFSET_AB==='1';
    if (compareOffsets) {
        assert(wrapped && candidates.length===2 && candidates[0][1]===candidates[1][1],
            'Compare offset variants on the same image, in wrapped or mixed-wrapped mode');
    }
    const burst=Number(process.env.VIOLET_BURST_MS||4);
    assert(Number.isInteger(burst) && burst>=1 && burst<=10);
    const id=x('search','--onlyvisible','--name','.*').split('\n').find(id=>
        x('getwindowgeometry',id).includes('1440x960'));
    assert(id,'Missing Weston window');
    const results=[];
    const inputs=rustCache||wrapped?fixtures.filter(([name])=>
        name===(wrapped?'source.md':'source.rs')):fixtures;
    for (const [name,data] of inputs) for (const {build,binary,variant,round} of trials(candidates)) {
        const dir=fs.mkdtempSync(path.join(root,'typing-'));
        const file=path.join(dir,name);
        fs.writeFileSync(file,data,{flag:'wx'});
        const childEnv={...env,GPUI_MEASUREMENTS:'1',XDG_STATE_HOME:dir};
        // Only the private app sees protocol logging. Consume it in memory
        // and retain relative times only, never log any protocol payload.
        if (stages) childEnv.WAYLAND_DEBUG='client';
        if (compareOffsets) childEnv.VIOLET_GLYPH_OFFSETS=build==='current'?'1':'0';
        if (rustCache) childEnv.VIOLET_WORD_CACHE=variant==='uncached'?'0':'1';
        const app=spawn(binary,[file],{env:childEnv});
        const stamps=[], paint=[], cpus=[], dispatch=[], traced=[];
        const observe=!!childEnv.VIOLET_GLYPH_TRACE;
        const prepared=observe?{hits:0,batches:[],busy:0}:null;
        let ready=false,adapter,panic=false,sampling=false;
        for (const stream of [app.stdout,app.stderr]) {
            let pending='';
            stream.on('data',chunk=>{
                const at=process.hrtime.bigint();
                const lines=(pending+chunk.toString()).split('\n');
                pending=lines.pop();
                for (const line of lines) {
                    if (stages && sampling && line.includes('wl_keyboard')) {
                        const value=dispatchUs(line);
                        if (value!==null) dispatch.push(value);
                    }
                    if (observe && line.startsWith('violet-glyph ')) {
                        if (line==='violet-glyph hit') prepared.hits++;
                        if (line==='violet-glyph busy') prepared.busy++;
                        const m=line.match(/ready=(\d+) bytes=(\d+) us=(\d+)/);
                        if (m) prepared.batches.push({masks:Number(m[1]),bytes:Number(m[2]),us:Number(m[3])});
                    }
                    adapter??=line.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
                    if (line.includes('editor ready')) ready=true;
                    if (line.includes('panicked')) panic=true;
                    if (/viewport shaped=[1-9]/.test(line)) {
                        stamps.push(at);
                        if (stages) traced.push(traceUs(line));
                        if (sampling)
                            cpus.push(lastCpu(app.pid));
                        paint.push(Number(line.match(/\bpaint_us=(\d+)/)?.[1]));
                    }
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
            // Limit only our child window thread for this diagnostic. The
            // compositor, sender, GPU and existing worker threads stay free.
            if (cpu) execFileSync('taskset',['-pc',cpu,String(app.pid)]);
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
            const result={name,build,variant,round,adapter,start_pss:before.pss,phases:[]};
            if (wrapped) {
                result.cpu_control=cpu?Number(cpu):'unrestricted';
                result.fixture=varied?'varied':'repeating';
                if (compareOffsets) result.glyph_offsets=build==='current';
            }
            const patterns=rustCache?[[marker,40]]:[[marker,40],[load,burst]];
            for (const [text,period] of patterns) {
                for(const insert of [true,false]) {
                    stamps.length=0;
                    paint.length=0;
                    cpus.length=0;
                    traced.length=dispatch.length=0;
                    sampling=wrapped && period===40;
                    const {sent,wall}=await inject(insert?text:'-'.repeat(text.length),period);
                    await wait(620);
                    sampling=false;
                    const phase={insert,period_ms:period,keys:text.length,callbacks:stamps.length};
                    const expected=insert?data.slice(0,8)+text+data.slice(8):data;
                    if(period===40) {
                        // Keep extra callbacks (e.g. syntax updates) in the
                        // count. Time only the first layout in each interval.
                        let next=0;
                        const traces=[];
                        phase.paint_us=[];
                        if (wrapped) phase.cpu_at_receipt=[];
                        const first=sent.map((time,i)=>{
                            while(stamps[next]<time)next++;
                            const end=sent[i+1]??(time+40_000_000n);
                            if (!(stamps[next]<end)) {
                                if (wrapped) phase.cpu_at_receipt.push(null);
                                if (stages) traces.push(null);
                                phase.paint_us.push(null);
                                return null;
                            }
                            assert(Number.isFinite(paint[next]));
                            if (wrapped) {
                                assert(Number.isInteger(cpus[next]));
                                if (cpu) assert.equal(cpus[next],Number(cpu));
                                phase.cpu_at_receipt.push(cpus[next]);
                            }
                            if (stages) traces.push(traced[next]);
                            phase.paint_us.push(paint[next]);
                            return Number(stamps[next]-time)/1000;
                        });
                        phase.missed_intervals=first.filter(x=>x===null).length;
                        // Keep all intervals if a callback was coalesced.
                        // Null is a censored observation, never a zero time.
                        phase.to_viewport_us=first;
                        if (stages) phase.timing=phases(sent,wall,dispatch,phase.paint_us,traces,first);
                    }
                    await save(expected);
                    phase.exact=true;
                    result.phases.push(phase);
                }
            }
            if (observe) {
                assert(prepared.batches.every(b=>b.masks<=96 && b.bytes<=128*1024));
                result.prepared=prepared;
            }
            const after=memory(app.pid);
            result.final_pss=after.pss;
            result.swap_pss=after.swap;
            const lat=result.phases.flatMap(p=>p.to_viewport_us||[]).filter(Number.isFinite);
            console.log('Continuous',variant??build,name,result.phases.map(p=>p.callbacks).join('/'),
                'verified',result.phases.reduce((s,p)=>s+p.keys,0),'timed',lat.length,
                'median/p99 us',quantile(lat,.5),quantile(lat,.99));
            results.push(result);
        } finally {
            sampling=false;
            if(app.exitCode===null&&!app.signalCode){const end=once(app,'exit');app.kill();await end;}
        }
        if (process.env.VIOLET_EPHEMERAL_FIXTURES==='1' && fs.readFileSync(file,'utf8')===data) {
            fs.unlinkSync(file);
        }
    }
    fs.writeFileSync(path.join(root,'continuous.json'),JSON.stringify(results)+'\n');
    console.log('Continuous results',root);
}
