// Time complete, visible structured views on the isolated Wayland desktop.
// Alternate the order and vary values so the text cache cannot serve all rows.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {spawn, execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import {memory} from './residency.mjs';

export async function dataView(root,env,candidates,rounds) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:3000}).trim();
    const out=[];
    const config=path.join(root,'violet');
    fs.mkdirSync(config,{recursive:true});
    fs.writeFileSync(path.join(config,'settings.toml'),'[formats]\njson = {template="json",view="data"}\n');
    const tasks=[
        ['cities.csv',200_000,Array.from({length:200_000},(_,i)=>
            '杭州,"西湖,北岸",'+i+','+(i%2===0)+',青色,'+(i%1000/100).toFixed(2)+'\r\n').join('')],
        ['cities.json',100_001,'[\n'+Array.from({length:20_000},(_,i)=>
            JSON.stringify({city:'杭州',active:i%2===0,length:i/100,note:'西湖,北岸'})).join(',\n')+'\n]'],
    ];
    const percentile=(a,q)=>a.toSorted((a,b)=>a-b)[Math.ceil(q*a.length)-1];
    for(let round=0;round<=rounds;round++) for(const [name,count,text] of tasks) {
        const file=path.join(root,name);
        fs.writeFileSync(file,text);
        for(const [build,image] of round%2 ? candidates : candidates.toReversed()) {
            const start=performance.now();
            const app=spawn(image,[file],{env:{...env,GPUI_MEASUREMENTS:'1',XDG_STATE_HOME:path.join(root,build)}});
            let log='',ready;
            for(const s of [app.stdout,app.stderr])s.on('data',chunk=>{
                log+=chunk.toString().replace(/\x1b\[[\d;]*m/g,'');
                if(ready===undefined && log.includes('data viewport rows='+count+' '))ready=performance.now()-start;
            });
            try {
                for(let i=0;i<100 && ready===undefined && app.exitCode===null;i++) await wait(50);
                assert(ready,log.slice(-1000));
                const adapter=log.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
                assert(adapter);
                await wait(600);
                const timings=()=>Object.fromEntries([...log.matchAll(/violet[\w:]*: ([a-z ]+) elapsed_ms=(\d+)/g)]
                    .map(([,stage,ms])=>[stage,Number(ms)]));
                if(process.env.VIOLET_DATA_STARTUP==='1') {
                    const m=memory(app.pid,true);
                    const indexed=log.match(/initial data indexed elapsed_us=(\d+)/);
                    const row={name,build,round,adapter,bytes:Buffer.byteLength(text),entries:count,
                        ready_ms:+ready.toFixed(2),stage_ms:timings(),index_us:indexed?+indexed[1]:null,
                        pss_kib:m.pss,anon_kib:m.anon,minor_faults:m.minor_faults,
                        major_faults:m.major_faults,swap_pss_kib:m.swap};
                    out.push(row);
                    console.log(round,build,name,row.ready_ms,row.anon_kib,'KiB anon',row.index_us,'us indexing');
                    continue;
                }
                const id=x('search','--onlyvisible','--name','.*').split('\n').find(id=>x('getwindowgeometry',id).includes('1440x960'));
                assert(id);
                x('windowfocus',id,'mousemove','--window',id,'680','455');
                await wait(250);
                const before=memory(app.pid,true);
                const stages=timings();
                log='';
                const actions=spawn('xdotool',['click','--repeat','120','--delay','28','5']);
                assert.equal((await once(actions,'exit'))[0],0);
                await wait(300);
                const frames=[...log.matchAll(/frame duration: ([\d.]+)(ns|µs|ms|s)\s/g)].map(([,v,unit])=>v*({ns:.001,'µs':1,ms:1000,s:1e6})[unit]);
                const rows=[...log.matchAll(/data viewport rows=(\d+) labels=(\d+) paint_us=(\d+)/g)];
                assert(frames.length>60 && rows.length>60 && rows.every(r=>+r[1]===count && +r[2]<400), log.slice(-900));
                const times=rows.map(r=>+r[3]);
                const sample={name,build,round,adapter,bytes:Buffer.byteLength(text),entries:count,ready_ms:+ready.toFixed(2),
                    stage_ms:stages,minor_faults:before.minor_faults,major_faults:before.major_faults,swap_pss_kib:before.swap,
                    pss_kib:before.pss,anon_kib:before.anon,scrolled_pss_kib:memory(app.pid).pss,
                    max_labels:Math.max(...rows.map(r=>+r[2])),frames:frames.length,frame_us:frames,paint_us:times,
                    paint_p50_us:percentile(times,.5),paint_p99_us:percentile(times,.99),frame_p99_us:percentile(frames,.99)};
                assert.equal(fs.readFileSync(file,'utf8'),text);
                out.push(sample);
                console.log(round,build,name,ready.toFixed(2),before.pss,'KiB',sample.paint_p99_us,'us view',sample.frame_p99_us,'us GPUI');
            } finally {
                if(app.exitCode===null && !app.signalCode) {const done=once(app,'exit');app.kill();await done;}
            }
        }
    }
    fs.writeFileSync(path.join(root,'data-view.json'),JSON.stringify({images:JSON.parse(fs.readFileSync(path.join(root,'images.json'))),samples:out},null,2)+'\n');
    if(process.env.VIOLET_EPHEMERAL_FIXTURES==='1')for(const [name,,text] of tasks){
        const file=path.join(root,name);
        if(fs.readFileSync(file,'utf8')===text)fs.unlinkSync(file);
    }
    console.log('Results',root);
}
