// Nested Wayland: VIOLET_SOAK_SECONDS=7200 VIOLET_GL=1 sh tools/wayland
// Software X11: VIOLET_SOAK_SECONDS=7200 sh tools/smoke soak
// Read PSS outside the app. Only disposable UTF-8 fixtures are ever edited.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {spawn,execFileSync} from 'node:child_process';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';
import {memory} from './residency.mjs';

const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:5000}).trim();
const models=[
    ['md','# 标题\n\n测量 **学习率** 与 $P(x,y)$，[参考](other.md) 和 `while`。\n\n',1000],
    ['rs','fn test_q(n: usize) -> usize { n + 10 }\n',350],
    ['py','def measure(t):\n    return t ** 2\n',350],
    ['jsonl','{"name":"武汉","value":3.1415,"enabled":true}\n',1300],
    ['txt','A line with 中文 and a link, 31.2\n',1800],
    ['csv','温度,时间,读数\n',1500],
    ['toml','temperature = 22\n',1],
    ['yaml','- item: 128\n',300],
    ['md','- [x] 表格\n\n| A | B |\n|---|---|\n|123|中文|\n\n',210],
    ['md','## 实验\n\n段落正文与 [目标](a.md)。\n\n',2000]
];

async function test(n,runFor,{root,exe,session,data,flush}) {
    const home=path.join(root,String(n)), dir=path.join(home,'fixtures');
    fs.mkdirSync(dir,{recursive:true});
    const probe=process.env.VIOLET_SOAK_CACHE_MIB
        ? (await import('./cache-pressure.mjs')).pressure(home,session,n) : null;
    const fixture=i=>{
        const [ext,line,count]=models[i%models.length];
        return [ext,line.repeat(count*(probe && ext!=='toml' ? probe.summary.multiplier : 1))];
    };
    const files=Array.from({length:n-1},(_,i)=>{
        const [ext,contents]=fixture(i);
        const file=path.join(dir,'item-'+i+'.'+ext);
        fs.writeFileSync(file,contents);return file;
    });
    const filename=probe?'anchor.md':'anchor.txt';
    const active=path.join(dir,filename);
    const a='\ufeff探针 value 123\r\nnext 🪶\r\n'+(probe?'**探针** $P(x,y)$。\r\n\r\n'.repeat(500):'');
    fs.writeFileSync(active,a);
    files.push(active);
    const env={...process.env,HOME:home,XDG_RUNTIME_DIR:home,XDG_CONFIG_HOME:home,XDG_STATE_HOME:home,
        VIOLET_TRACE:'1',GIT_CONFIG_NOSYSTEM:'1',GIT_CONFIG_GLOBAL:'/dev/null',
        VK_DRIVER_FILES:process.env.VIOLET_SOAK_ICD||'/usr/share/vulkan/icd.d/lvp_icd.json'};
    if(session){
        // Only the isolated compositor launched by wayland.mjs can supply
        // this runtime. xdotool stays connected to its enclosing Xvfb.
        assert.equal(session.WAYLAND_DISPLAY,'violet-test');
        assert(!session.DISPLAY && session.XDG_STATE_HOME===root);
        env.XDG_RUNTIME_DIR=session.XDG_RUNTIME_DIR;
        env.WAYLAND_DISPLAY=session.WAYLAND_DISPLAY;
        if(session.VK_DRIVER_FILES)env.VK_DRIVER_FILES=session.VK_DRIVER_FILES;
        else delete env.VK_DRIVER_FILES;
        delete env.DISPLAY;
    }else delete env.WAYLAND_DISPLAY;
    const run={tabs:n,samples:[],cycles:0,edits:0,restored:0};data.runs.push(run);
    if(probe)run.pressure=probe.summary;
    const proc=spawn(exe,[dir,...files],{env,cwd:dir});
    let log='',opened=0,evictions=0,stopped=false,ledger;
    proc.on('exit',()=>stopped=true);
    for(const stream of [proc.stdout,proc.stderr]){
        let pending='';
        stream.on('data',b=>{
            const lines=(pending+b).replace(/\x1b\[[\d;]*m/g,'').split('\n');
            pending=lines.pop();
            for(const line of lines){
                probe?.observe(line);
                if(line.includes('buffer ready'))opened++;
                run.adapter??=line.match(/Selected GPU adapter: (.+)/)?.[1];
                if(line.includes('projection evicted'))evictions++;
                if(line.includes('released idle arenas'))run.trimmed=true;
                if(line.includes('memory ledger'))ledger=Object.fromEntries([...line.matchAll(/(\w+)=(\d+)/g)].map(m=>[m[1],+m[2]]));
                if(line.includes('panicked'))run.panic=true;
                log=(log+line+'\n').slice(-4096);
            }
        });
    }
    async function until(check,msg){
        for(let i=0;i<440&&!stopped&&!run.panic;i++){if(check())return;await wait(25)}
        assert.fail(msg+' '+JSON.stringify({opened,ledger})+'\n'+log.slice(-850));
    }
    const key=(...keys)=>x('key','--clearmodifiers','--delay','20',...keys);
    const read=()=>fs.readFileSync(active,'utf8');
    const started=performance.now();
    async function sample(label){
        ledger=null;key('ctrl+alt+m');
        await until(()=>ledger,'No memory report');
        await wait(180);
        const recent=memory(proc.pid,label!=='mixed');
        if(recent.pss_kib){
            recent.intel_driver_kib=recent.pss_kib['libvulkan_intel.so']??null;
            // File mappings can include names from the host's font library.
            delete recent.pss_kib;
            delete recent.thread_groups;
        }
        const sample={label,elapsed_s:+((performance.now()-started)/1000).toFixed(2),evictions,...recent,ledger};
        run.samples.push(sample);flush();
        console.log('sample',n,label,sample.elapsed_s,sample.pss,sample.swap,ledger.loaded);
        key('ctrl+1');await wait(110);
    }
    async function focus(){
        key('ctrl+p');await wait(75);
        x('type','--delay','10',filename);await wait(170);key('Return');await wait(115);
    }
    async function verify(){
        await focus();
        key('ctrl+Home','x','ctrl+s');
        await until(()=>read()==='\ufeffx'+a.slice(1),'unexpected save');
        key('ctrl+z','ctrl+s');
        await until(()=>read()===a,'unexpected undo');
        run.restored++;
    }
    try{
        await until(()=>opened===n,'A batch open was lost');
        await wait(350);
        assert(run.adapter,'Missing rendering backend');
        const id=session ? x('search','--onlyvisible','--name','.*').split('\n').find(id=>
            x('getwindowgeometry',id).includes('1440x960')) :
            x('search','--onlyvisible','--name','Violet').split('\n')[0];
        assert(id);
        x('windowfocus',id);
        if(session){x('mousemove','--window',id,'680','455');await wait(150);}
        await sample('opened');
        assert.equal(ledger.loaded,n);
        await verify();
        if(probe){
            await focus();key('ctrl+Home','q');await wait(100);
            assert.equal(read(),a);
        }
        for(let i=0;i<n;i++){
            key('ctrl+Tab');await wait(65);
        }
        await wait(600);await sample('visited');
        if(probe){
            await probe.measure({focus,until,key,read,original:a});
            await sample('revisited');
        }
        const editStart=performance.now();
        let nextSample=editStart+60000;
        while(performance.now()-editStart<runFor*1000){
            const next=performance.now()+2250;
            await focus();
            key('ctrl+Home','z');await wait(70);key('ctrl+s');
            await until(()=>read()==='\ufeffz'+a.slice(1),'mixed edit lost');
            key('ctrl+shift+f');await wait(75);key('ctrl+a');
            x('type','--delay','8','target');
            await wait(100);key('Escape','ctrl+z','ctrl+s');
            await until(()=>read()===a,'mixed undo lost');
            run.restored++;run.edits+=2;
            const steps=run.cycles%12+1;
            for(let i=0;i<steps;i++){key('ctrl+Tab');await wait(60);}
            key('Next','Prior');run.cycles++;
            if(performance.now()>=nextSample){await sample('mixed');nextSample+=60000;}
            await wait(Math.max(0,next-performance.now()));
        }
        run.edit_seconds=+((performance.now()-editStart)/1000).toFixed(2);
        await verify();await sample('end');
        assert(!run.panic);
        key('ctrl+1');
        for(let i=0;i<n;i++){key('ctrl+w');await wait(35)}
        const closed=performance.now();
        await wait(1200);await sample('closed');
        if(process.env.VIOLET_SOAK_STAGES==='1'){
            for(const seconds of [5,30]){
                await wait(Math.max(0,closed+seconds*1000-performance.now()));
                await sample('closed-'+seconds+'s');
            }
        }
        assert.equal(ledger.loaded,0);assert.equal(read(),a);
        key('ctrl+q');
        for(let i=0;i<100 && !stopped;i++)await wait(50);
        assert.equal(proc.exitCode,0);
        for(const [i,file] of files.entries()){
            assert(fs.lstatSync(file).isFile() && path.dirname(file)===dir);
            assert.equal(fs.readFileSync(file,'utf8'),file===active?a:fixture(i)[1]);
        }
        run.verified_files=files.length;
        if(process.env.VIOLET_EPHEMERAL_FIXTURES!=='0'){
            for(const file of files)fs.unlinkSync(file);
        }
        run.passed=true;
        console.log('PASS',n,run.edit_seconds,run.cycles);flush();
    }finally{
        if(!stopped)proc.kill();flush();
    }
}
export async function soak(root,session,exe) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    const seconds=Number(process.env.VIOLET_SOAK_SECONDS||20);
    assert(Number.isInteger(seconds) && seconds>=1);
    const data={sha256:createHash('sha256').update(fs.readFileSync(exe)).digest('hex'),
        seconds,platform:session?'Weston on Xvfb':'Xvfb',runs:[]};
    const flush=()=>{
        const file=path.join(root,'report.json');
        fs.writeFileSync(file+'.part',JSON.stringify(data)+'\n');
        fs.renameSync(file+'.part',file);
    };
    console.log('Soak output',root);
    for(const n of (process.env.VIOLET_SOAK_TABS||'50,100').split(',').map(Number)){
        assert(n===50||n===100);
        await test(n,n===50?Math.min(15,seconds):seconds,{root,exe,session,data,flush});
    }
}

if(fileURLToPath(import.meta.url)===path.resolve(process.argv[1]||'')){
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    fs.mkdirSync(path.resolve('target/qa'),{recursive:true});
    await soak(fs.mkdtempSync(path.resolve('target/qa/soak-')),null,
        path.resolve(process.env.VIOLET_BINARY || 'target/release/violet'));
}
