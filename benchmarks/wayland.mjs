// Isolated Weston session. Synthetic input stays inside Xvfb.
import { spawn, execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { setTimeout as wait } from 'node:timers/promises';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';
import { memory } from './residency.mjs';
import { createHash } from 'node:crypto';
const project=fileURLToPath(new URL('../',import.meta.url));
const root=fs.mkdtempSync(path.join(project,'target/bench-'));
const env={...process.env,XDG_RUNTIME_DIR:root,XDG_STATE_HOME:root,XDG_CONFIG_HOME:root,WAYLAND_DISPLAY:'violet-test',VIOLET_TRACE:'1',VK_DRIVER_FILES:process.env.VK_DRIVER_FILES||'/usr/share/vulkan/icd.d/intel_icd.json'};
delete env.DISPLAY;
const empty=path.join(root,'Empty');fs.mkdirSync(empty);
const large=path.join(root,'TenMiB.txt');fs.writeFileSync(large,('0123456789abcde\n').repeat(655360));
const example=path.join(project,'docs/example/Gradient descent.md');
if (!process.env.XAUTHORITY?.includes('xvfb-run')) throw Error('Run with tools/wayland');
const weston=spawn('weston',['--backend=x11','--renderer='+ (process.env.VIOLET_GL?'gl':'pixman'),'--idle-time=0','--socket=violet-test','--no-config','--width=1440','--height=960','--log='+path.join(root,'weston.log')],{env:{...env,DISPLAY:process.env.DISPLAY},stdio:'ignore'});
async function stop(proc){if(proc.exitCode===null&&proc.signalCode===null){const end=once(proc,'exit');proc.kill();await end;}}
const measurements=[];
const rounds=Number(process.env.VIOLET_ROUNDS || 1);
const idleOnly=process.env.VIOLET_IDLE_ONLY==='1';
const training=process.env.VIOLET_TRAIN==='1';
const massif=process.env.VIOLET_MASSIF==='1';
const refine=process.env.VIOLET_REFINE;
const profiling=training||massif||!!refine;
const cold=process.env.VIOLET_COLD_COPY==='1';
const copies=new Set();
const candidates=[['current',path.resolve(process.env.VIOLET_BINARY || path.join(project,'target/release/violet'))]];
if(process.env.VIOLET_COMPARE) candidates.push(['baseline',path.resolve(process.env.VIOLET_COMPARE)]);
// Interleave one binary with and without a single startup optimization.
// Changing the link layout in a second build would also change page faults.
const toggle=process.env.VIOLET_STARTUP_AB;
if(toggle) {
    assert(['VIOLET_READAHEAD','VIOLET_PIPELINE_PREPARE','VIOLET_WORD_CACHE'].includes(toggle));
    assert(!profiling && candidates.length===1 && rounds>1 && !(toggle in env));
    assert(!['VIOLET_TRACE_VIEW','VIOLET_DATA_VIEW','VIOLET_MD_TABS','VIOLET_CONTINUOUS','VIOLET_VIEWPORT']
        .some(k=>process.env[k]),'Only supported for startup comparisons');
    candidates.push(['baseline',candidates[0][1]]);
}
if(process.env.VIOLET_SYSTEM_GPU) delete env.VK_DRIVER_FILES;

// Only advise our own fresh, single-link copies. Leave the user's executable,
// shared libraries, sample files, system caches and driver caches alone.
function evictCopy(file) {
    if(!copies.has(file)) throw Error('Expected a temporary benchmark executable');
    for(let attempt=0;attempt<3;attempt++) {
        execFileSync('python3',['-c',`
import os,sys
fd=os.open(sys.argv[1],os.O_RDWR|os.O_NOFOLLOW)
if os.fstat(fd).st_nlink!=1: raise RuntimeError('not a private copy')
os.fsync(fd)
os.posix_fadvise(fd,0,0,os.POSIX_FADV_DONTNEED)
os.close(fd)
`,file]);
        if(execFileSync('fincore',['-rno','PAGES',file],{encoding:'utf8'}).trim()==='0') return;
    }
    throw Error('Could not verify zero cached executable pages');
}

async function watchPixels(task) {
    assert(!profiling && [empty,example,large].includes(task),'Synthetic startup tasks only');
    const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:4000}).trim();
    await wait(350);
    const id=x('search','--onlyvisible','--name','.*').split('\n').find(id=>
        x('getwindowgeometry',id).includes('1440x960'));
    assert(id,'Missing nested Weston window');
    x('mousemove','--window',id,'2','2');
    const observer=spawn('python3',['-B',path.join(project,'benchmarks/visible.py'),id,
        task===empty?'empty':'document'],{stdio:['pipe','pipe','inherit']});
    const end=once(observer,'close');
    let result='';
    observer.stdout.on('data',part=>result+=part);
    for(let i=0;i<200 && observer.exitCode===null && !result.includes('ready\n');i++)await wait(10);
    if(!result.includes('ready\n')) {
        await stop(observer);
        throw Error('No pixel observer');
    }
    return {observer,read:async start=>{
        if(observer.exitCode===null && !observer.signalCode)
            observer.stdin.end(String(start)+'\n');
        const [code]=await end;
        assert.equal(code,0,'Pixel observation failed');
        return JSON.parse(result.trim().split('\n').at(-1));
    }};
}

async function sample([build,binary], task, round, collectPages) {
    const state={build,round,task:path.basename(task)};
    const freshHome=process.env.VIOLET_FRESH_CACHE_HOME==='1';
    const fresh=freshHome||process.env.VIOLET_FRESH_FONTS==='1';
    const childEnv=fresh||toggle?{...env}:env;
    if(fresh) childEnv.VIOLET_FONT_CACHE=path.join(root,'font-catalog-'+measurements.length);
    if(toggle) {
        state.toggle=toggle;
        state.enabled=build==='current';
        if(!state.enabled) childEnv[toggle]='0';
    }
    if(fresh)assert(!fs.existsSync(childEnv.VIOLET_FONT_CACHE));
    if(freshHome) {
        assert(!profiling,'Fresh cache home is a timing experiment');
        childEnv.XDG_CACHE_HOME=fs.mkdtempSync(path.join(root,'empty-cache-'));
        // Keep the compositor and the real desktop on their original caches.
        childEnv.MESA_SHADER_CACHE_DIR=path.join(childEnv.XDG_CACHE_HOME,'driver');
        assert.equal(fs.readdirSync(childEnv.XDG_CACHE_HOME).length,0);
        state.fresh_cache_home=true;
    }
    if(cold) {
        evictCopy(binary);
        state.executable_pages_before=0;
    }
    const pixels=process.env.VIOLET_VISIBLE==='1'?await watchPixels(task):null;
    const startNs=pixels?process.hrtime.bigint():null;
    const start=performance.now();
    // Keep profiling out of the timed path. Pin the test driver before launch
    // because GPU selection can re-exec the process under instrumentation.
    const app=profiling && !collectPages ? spawn('valgrind',[
        ...(massif ? ['--tool=massif','--threshold=0.5','--detailed-freq=1','--max-snapshots=25',
            '--massif-out-file='+path.join(root,`heap-${measurements.length}`)] :
            ['--tool=callgrind','--demangle=no','--compress-strings=no',
            '--callgrind-out-file='+path.join(root,`calls-${measurements.length}`)]),binary,task,
    ],{env:{...childEnv,VIOLET_GPU:'system',__EGL_VENDOR_LIBRARY_FILENAMES:''}}) : spawn(binary,[task],{env:childEnv});
    let logs='';
    const marker=task===empty||task===process.env.VIOLET_MILLION?'root entries painted':'first document paint';
    function data(b) {
        logs+=b.toString().replace(/\x1b\[[\d;]*m/g,'');
        for(const [name,label] of [['buffer_ms','buffer ready'],['paint_ms',marker],['window_ms','window drawn'],['editable_ms','editor ready']]) {
            if(state[name]===undefined && logs.includes(label)) state[name]=Math.round(performance.now()-start);
        }
    }
    app.stdout.on('data',data);app.stderr.on('data',data);
    try {
        for(let i=0;i<(profiling?1200:100) && app.exitCode===null && !app.signalCode && !state.paint_ms;i++)await wait(50);
        // Callgrind can still be submitting the first frame when paint is logged.
        // Include the first Wayland callbacks in the layout profile only.
        await wait(collectPages ? 120 : training ? 4000 : 600);
        const proc='/proc/'+app.pid;
        if(!fs.existsSync(proc)||!state.paint_ms)throw Error(logs.slice(-1800));
        if(build==='current' && (task===example||task===large||process.env.VIOLET_EXAMPLES) && !state.editable_ms)throw Error('Missing editable event: '+logs.slice(-1200));
        if(collectPages) return collectPages(app.pid);
        if(profiling){
            console.log('Profiled',state.task,logs.match(/Selected GPU adapter: ([^\n]+)/)?.[1]);
            measurements.push(state);
            return;
        }
        if(rounds===1){
            const ticks=()=>fs.readFileSync(proc+'/stat','utf8').split(' ').slice(13,15).reduce((a,b)=>a+Number(b),0);
            if(idleOnly){
                const warm=ticks();await wait(5000);
                state.first_5s_ticks=ticks()-warm;
            }
            const begin=ticks();const now=performance.now();await wait(Number(process.env.VIOLET_IDLE_MS||1200));
            state.idle_ms=Math.round(performance.now()-now);
            state.idle_cpu_pct=Number(((ticks()-begin)*1000/(performance.now()-now)).toFixed(2));
        }
        if(pixels) state.pixels=await pixels.read(startNs);
        Object.assign(state,memory(app.pid,true));
        state.pss_MiB=Number((state.pss/1024).toFixed(1));
        state.anon_kib=state.anon;
        state.adapter=logs.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
        state.loader_in_process=logs.includes('integrated loader configured in process');
        const load=logs.match(/file load finished elapsed_us=(\d+) queue_us=(\d+)/);
        if(load) {
            state.file_load_us=Number(load[1]);
            state.file_queue_us=Number(load[2]);
        }
        if(fresh){
            state.new_catalog_bytes=fs.statSync(path.join(childEnv.VIOLET_FONT_CACHE,'violet','font-catalog-v1')).size;
            assert(state.new_catalog_bytes>8);
        }
        if(freshHome) {
            const dir=childEnv.MESA_SHADER_CACHE_DIR;
            state.driver_cache_files=fs.existsSync(dir)
                ?fs.readdirSync(dir,{withFileTypes:true,recursive:true}).filter(item=>item.isFile()).length
                :0;
        }
        if(process.env.VIOLET_GRAPHICS_TRACE && task===empty) {
            console.log(logs.split('\n').filter(l=>/warn|error|vulkan|adapter|renderer|failed/i.test(l)).slice(-30).join('\n'));
        }
        state.elapsed=logs.split('\n').filter(l=>l.includes('elapsed_ms=')).map(l=>l.split('violet').at(-1));
        state.stage_ms=Object.fromEntries([...logs.matchAll(/violet[\w:]*: ([a-z ]+) elapsed_ms=(\d+)/g)]
            .map(([,stage,ms])=>[stage,Number(ms)]));
        console.log(round,build,state.task,state.buffer_ms,state.paint_ms,state.editable_ms,state.pss_MiB,state.threads,state.adapter);
        measurements.push(state);
    } finally {
        if(pixels && pixels.observer.exitCode===null) await stop(pixels.observer);
        await stop(app);
    }
}
try{
    if(!Number.isInteger(rounds)||rounds<1||rounds>50)throw Error('Expected 1 to 50 rounds');
    for(let i=0;i<100&&!fs.existsSync(path.join(root,'violet-test'));i++)await wait(50);
    if(weston.exitCode!==null||!fs.existsSync(path.join(root,'violet-test')))throw Error(fs.readFileSync(path.join(root,'weston.log'),'utf8').slice(-1500));
    const images=Object.fromEntries(candidates.map(([name,file])=>[name,{
        bytes:fs.statSync(file).size,sha256:createHash('sha256').update(fs.readFileSync(file)).digest('hex'),
    }]));
    fs.writeFileSync(path.join(root,'images.json'),JSON.stringify(images,null,2));
    if(cold) {
        if(profiling || rounds<2 || process.env.VIOLET_VIEWPORT || process.env.VIOLET_MD_TABS || process.env.VIOLET_DATA_VIEW || process.env.VIOLET_TRACE_VIEW)
            throw Error('Cold copies require a multi-round startup run');
        for(const candidate of candidates) {
            const [name,file]=candidate;
            const dir=path.join(root,'copy-'+name);
            fs.mkdirSync(dir);
            const copy=path.join(dir,'violet');
            fs.copyFileSync(file,copy,fs.constants.COPYFILE_EXCL);
            copies.add(copy);
            fs.chmodSync(copy,0o700);
            if(createHash('sha256').update(fs.readFileSync(copy)).digest('hex')!==images[name].sha256)
                throw Error('Unexpected benchmark copy');
            candidate[1]=copy;
        }
    }
    if(refine) {
        assert(!training && !massif && !cold && candidates.length===1);
        const file=candidates[0][1];
        execFileSync(process.execPath,[path.join(project,'tools/startup-order.mjs'),file,refine,'--check']);
        const {recordPages,refinePages}=await import('../tools/startup-pages.mjs');
        const samples=[];
        for(const task of [empty,example,large]) {
            samples.push(await sample(candidates[0],task,0,pid=>recordPages(pid,true)));
        }
        fs.writeFileSync(path.join(root,'data-pages.json'),JSON.stringify(samples));
        await refinePages(file,refine,root,samples);
        console.log('Refined profile',root);
    }else if(profiling){
        if(massif && training) throw Error('Select one profiler at a time');
        console.log(massif?'Heap directory':'Training directory',root);
        if (training) {
            execFileSync('valgrind', ['--tool=callgrind','--demangle=no','--compress-strings=no',
                '--callgrind-out-file='+path.join(root,'calls-boot'), candidates[0][1], '--version'],
                {env,timeout:30000,stdio:'ignore'});
            const {recordPages}=await import('../tools/startup-pages.mjs');
            const samples=[];
            try {
                for(const task of [empty,example,large]) {
                    samples.push(await sample(candidates[0],task,0,recordPages));
                }
                fs.writeFileSync(path.join(root,'data-pages.json'),JSON.stringify(samples));
            } catch (err) {
                if (!['EPERM','EACCES','ENOENT'].includes(err.code)) throw err;
                console.log('Page information unavailable, collecting call order only');
            }
        }
        for(const task of [empty,example,large])await sample(candidates[0],task,0);
    }else if(process.env.VIOLET_TRACE_VIEW){
        const {traceView}=await import("./trace-view.mjs");
        await traceView(root,env,candidates,rounds);
    }else if(process.env.VIOLET_DATA_VIEW){
        const {dataView}=await import("./data-view.mjs");
        await dataView(root,env,candidates,rounds);
    }else if(process.env.VIOLET_MD_TABS){
        const {markdownTabs}=await import('./markdown-tabs.mjs');
        await markdownTabs(root,env,candidates,rounds);
    }else if(process.env.VIOLET_CONTINUOUS){
        const {continuous}=await import('./continuous.mjs');
        await continuous(root, env, process.env.VIOLET_REVERSE === '1' ? candidates.toReversed() : candidates);
    }else if(process.env.VIOLET_VIEWPORT){
        const {viewport}=await import('./viewport.mjs');
        await viewport(root, env, process.env.VIOLET_REVERSE === '1' ? candidates.toReversed() : candidates);
    }else{
    const requested=process.env.VIOLET_STARTUP_TASK;
    const singleTask=new Map([['empty',empty],['markdown',example],['large',large]]);
    if(requested)assert(singleTask.has(requested) && !idleOnly && !process.env.VIOLET_EXAMPLES
        && !process.env.VIOLET_MILLION,'Choose a single synthetic startup task');
    const tasks=requested?[singleTask.get(requested)]:process.env.VIOLET_EXAMPLES?[
        'code/measure.py','data/observations.csv','data/stations.json','data/report.toml','data/pipeline.yaml',
    ].map(name=>path.join(project,'docs',name)):idleOnly?[empty]:rounds===1?[empty,example,large,example]:[empty,example,large];
    if(process.env.VIOLET_MILLION)tasks.push(process.env.VIOLET_MILLION);
    for(let round=rounds===1?1:0;round<=rounds;round++){
        for(const task of tasks){
            for(const build of (round%2?candidates:[...candidates].reverse()))await sample(build,task,round);
        }
    }
    fs.writeFileSync(path.join(root,'results.json'),JSON.stringify(measurements,null,2));
    console.log('Results',root);
    }
}finally{
    await stop(weston);
    for(const file of copies) fs.unlinkSync(file);
}
