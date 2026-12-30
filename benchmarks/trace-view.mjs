// Measure process launch to the first decoded event and real list interaction.
// All workspaces and input events belong to the isolated Weston desktop.
import assert from 'node:assert/strict';
import {spawn, execFileSync} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {memory} from './residency.mjs';

async function fingerprint(file, end) {
    const hash=createHash('sha256');
    for await(const block of fs.createReadStream(file,{end:end-1}))hash.update(block);
    return hash;
}

// Edit only the final field of the synthetic log. Hash the unchanged prefix
// in a stream to avoid loading a second 100 MiB text into the benchmark host.
async function editTail(x,file,n,bytes) {
    const tail=body=>Buffer.from(JSON.stringify({
        type:'response_item',payload:{type:'message',role:'assistant',content:body},
    })+'\n');
    const before=tail('本次读数为 '+(n-1)+'。');
    const updated=tail('x');
    const original=(await fingerprint(file,bytes)).digest('hex');
    const prefix=await fingerprint(file,bytes-before.length);
    assert.equal(prefix.copy().update(before).digest('hex'),original);
    const save=async (expected,length)=>{
        const ino=fs.statSync(file).ino;
        x('key','ctrl+s');
        for(let i=0;i<600 && fs.statSync(file).ino===ino;i++)await wait(20);
        assert.notEqual(fs.statSync(file).ino,ino,'Missing atomic save');
        assert.equal(fs.statSync(file).size,length);
        assert.equal((await fingerprint(file,length)).digest('hex'),expected);
        await wait(250);
    };
    for(const key of ['Return','ctrl+a','x','ctrl+Return']) {
        x('key','--clearmodifiers',key);await wait(190);
    }
    assert.equal((await fingerprint(file,bytes)).digest('hex'),original,'Edit wrote before save');
    await save(prefix.update(updated).digest('hex'),bytes-before.length+updated.length);
    x('key','ctrl+z');await wait(230);
    await save(original,bytes);
}

// All names are fixed and opened exclusively in a new disposable workspace.
export function traceFixtures(root,long=false,onlyLong=false,varied=false){
    // Same JSONL record lengths and whitespace as the repeating case.
    // The independent stream is deterministic and never uses private input.
    let state=213404;
    const variant=text=>{
        if(!varied||!text)return text;
        const buf=Buffer.from(text);
        for(let i=0;i<buf.length;i++)if(buf[i]!==32){
            state=(Math.imul(state,1664525)+1013904223)>>>0;
            buf[i]=97+((state>>>16)%26);
        }
        return buf.toString();
    };
    const tasks=[
        ['rollout.jsonl',10000,4],
        ['messages.json',30000,2],
        ['large.jsonl',6000,4],
    ];
    if(long)tasks.push(['large-history.jsonl',25000,4]);
    if(onlyLong){
        assert.equal(tasks.at(-1)[0],'large-history.jsonl');
        tasks.splice(0,tasks.length-1);
    }
    for(const [name,n] of tasks) {
        const lines=name.endsWith('jsonl');
        const extra=name.startsWith('large') ? 'sample only '.repeat(340):'';
        const fd=fs.openSync(path.join(root,name),'wx');
        if (!lines) fs.writeSync(fd,'{"messages":[');
        for(let i=0;i<n;i++){
            const input={role:'user',content:'观测记录 '+i+'，按站点整理。'};
            const output={role:'assistant',content:'本次读数为 '+i+'。'};
            if(lines){
                const call_id='sample-'+i;
                for(const payload of [
                    {type:'message',...input},
                    {type:'function_call',name:'read_table',call_id,arguments:'{"row":'+i+'}'},
                    {type:'function_call_output',call_id,output:'北岸 '+i+'\n湖心 '+(i+1)+'\n'+variant(extra)},
                    {type:'message',...output},
                ]) fs.writeSync(fd,JSON.stringify({type:'response_item',payload})+'\n');
            }else {
                fs.writeSync(fd,(i===0?'':',')+JSON.stringify(input)+','+JSON.stringify(output));
            }
        }
        if(!lines) fs.writeSync(fd,']}\n');
        fs.closeSync(fd);
    }
    return tasks;
}

export async function traceView(root,env,images,rounds) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:4000}).trim();
    const varied=process.env.VIOLET_TRACE_VARIED==='1';
    const tasks=traceFixtures(root,process.env.VIOLET_TRACE_LONG==='1',
        process.env.VIOLET_TRACE_ONLY_LONG==='1',varied);
    const samples=[];
    for(let round=0;round<=rounds;round++)for(const [name,n,per] of tasks){
        const file=path.join(root,name);
        const bytes=fs.statSync(file).size;
        for(const [build,image] of round%2?images:images.toReversed()){
            const start=performance.now();
            const proc=spawn(image,[file],{env:{...env,GPUI_MEASUREMENTS:'1',XDG_STATE_HOME:path.join(root,build)}});
            let log='',ready,partial;
            for(const stream of [proc.stdout,proc.stderr]) stream.on('data',b=>{
                log+=b.toString().replace(/\x1b\[[\d;]*m/g,'');
                if(!partial&&log.includes('previewed trajectory prefix'))partial=performance.now()-start;
                if(!ready&&log.includes('trajectory viewport rows='+(n*per)))ready=performance.now()-start;
            });
            try{
                for(let i=0;i<160&&!ready&&proc.exitCode===null;i++)await wait(50);
                assert(ready,log.slice(-500));
                const adapter=log.match(/Selected GPU adapter: ([^\n]+)/)?.[1];assert(adapter);
                await wait(600);
                const id=x('search','--onlyvisible','--name','.*').split('\n').find(id=>
                    x('getwindowgeometry',id).includes('1440x960'));
                assert(id);x('windowfocus',id);await wait(180);
                const before=memory(proc.pid,true);
                const initialLog=log;
                const index=log.match(/initial data indexed elapsed_us=(\d+)/);
                log='';
                const keys=spawn('xdotool',['key','--repeat','60','--delay','42','Down']);
                assert.equal((await once(keys,'exit'))[0],0);
                await wait(240);
                const frames=[...log.matchAll(/frame duration: ([\d.]+)(ns|µs|ms|s)\s/g)]
                    .map(([,v,unit])=>v*({ns:.001,'µs':1,ms:1000,s:1e6})[unit]);
                const paint=frames.toSorted((a,b)=>a-b);
                assert(paint.length>=50,log.slice(-500));
                assert((log.match(/trajectory viewport rows=/g)||[]).length>=50);
                const visited=new Set([...log.matchAll(/trajectory viewport rows=\d+ event=(\d+)/g)].map(m=>+m[1]));
                assert(visited.size>=50 && visited.has(61),String(visited.size));
                log='';
                x('key','ctrl+End');await wait(350);
                assert(log.includes('trajectory viewport rows='+(n*per)+' event='+(n*per)),log.slice(-480));
                const after=memory(proc.pid);
                const edit=name==='large-history.jsonl';
                if(edit)await editTail(x,file,n,bytes);
                const row={build,name,round,adapter,bytes,varied,rows:n*per,ready_ms:+ready.toFixed(2),
                    index_us:index?Number(index[1]):null,tail_edit_verified:edit,
                    preview_ms:partial?+partial.toFixed(2):null,
                    overlapped_index_us:Number(/streaming index complete overlap_us=(\d+)/.exec(initialLog)?.[1])||null,
                    pss_kib:before.pss,anon_kib:before.anon,swap_pss_kib:before.swap,major_faults:before.major_faults,
                    final_pss_kib:after.pss,final_swap_pss_kib:after.swap,frames:paint.length,frame_us:frames,distinct_events:visited.size,
                    median_us:paint[paint.length>>1],p99_us:paint[Math.ceil(.99*paint.length)-1],last_event_verified:true};
                samples.push(row);
                console.log('Trace sample',build,round,name,bytes,row.ready_ms,row.pss_kib,row.p99_us);
            }finally{
                if(proc.exitCode===null&&!proc.signalCode){const end=once(proc,'exit');proc.kill();await end;}
            }
        }
    }
    fs.writeFileSync(path.join(root,'trace-view.json'),JSON.stringify({
        images:JSON.parse(fs.readFileSync(path.join(root,'images.json'))),samples,
    },null,2)+'\n');
    if(process.env.VIOLET_EPHEMERAL_FIXTURES==='1')for(const [name] of tasks)fs.unlinkSync(path.join(root,name));
    console.log('Trace views',root);
}
