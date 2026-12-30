// Exercise the two workspace limits independently. All keys go to a private X server.
// VIOLET_BINARY=dist/violet sh tools/smoke workspace
import assert from 'node:assert/strict';
import {execFileSync,spawn} from 'node:child_process';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {memory} from './residency.mjs';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const binary=fs.realpathSync(process.env.VIOLET_BINARY||'dist/violet');
const report={binary_sha256:createHash('sha256').update(fs.readFileSync(binary)).digest('hex')};
const temp=fs.mkdtempSync(path.join(os.tmpdir(),'violet-review-'));
const roots=['first','second'].map(k=>path.join(temp,k));
const count=10050, batch=100;
const target=path.join(roots[1],'target.md');
const note='\ufeff中文 🐇 anchor\r\n';
const original=i=>'\ufeff测试 '+i+' oldvalue 🐇 oldvalue\r\n';
const file=i=>path.join(roots[1],'batch-'+String(i).padStart(3,'0')+'.txt');
const read=f=>fs.readFileSync(f,'utf8');
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:5000}).trim();
const key=async k=>{ x('key','--clearmodifiers',k);await wait(160); };
const type=async s=>{x('type','--delay','15',s);await wait(220);};
const verify=()=>{
    assert.equal(read(target),note);
    for(let i=0;i<batch;i++)assert.equal(read(file(i)),original(i));
};
const env={...process.env,VIOLET_TRACE:'1',HOME:temp,XDG_RUNTIME_DIR:temp,
    XDG_CONFIG_HOME:temp,XDG_CACHE_HOME:temp,XDG_STATE_HOME:temp,
    GIT_CONFIG_NOSYSTEM:'1',GIT_CONFIG_GLOBAL:'/dev/null',
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;

let app,exited,logs='';
async function until(check,what){
    for(let n=0;n<750&&app.exitCode===null&&!app.signalCode;n++){
        if(check())return;
        await wait(20);
    }
    assert.fail(what+'\n'+logs.slice(-900));
}
try{
    for(const folder of roots)fs.mkdirSync(folder);
    // Even if filesystem iteration order changes, all matches in the
    // first root come before the exact match in the second root.
    for(let i=0;i<count;i++){
        const dir=path.join(roots[0],'set-'+Math.floor(i/250));
        if(i%250===0)fs.mkdirSync(dir);
        fs.writeFileSync(path.join(dir,'target-'+i+'.md'),'',{flag:'wx'});
    }
    fs.writeFileSync(target,note,{flag:'wx'});
    for(let i=0;i<batch;i++)fs.writeFileSync(file(i),original(i),{flag:'wx'});
    fs.writeFileSync(path.join(roots[1],'many.txt'),'capmarker '.repeat(10003),{flag:'wx'});
    app=spawn(binary,roots,{env,cwd:temp});
    exited=once(app,'exit');
    for(const stream of [app.stdout,app.stderr])stream.on('data',b=>{
        logs=(logs+b.toString().replace(/\x1b\[[\d;]*m/g,'')).slice(-65536);
        if(logs.includes('panicked'))report.panic=true;
    });
    await until(()=>logs.includes('window drawn'),'Missing window');
    await wait(700);
    const id=x('search','--onlyvisible','--name','Violet').split('\n')[0];
    x('windowfocus',id);
    await key('ctrl+p');await type('target.md');await wait(900);
    await key('Return');
    await until(()=>logs.includes('editor ready'),'Exact path did not open');
    await key('ctrl+Home');await key('x');verify();await key('ctrl+s');
    await until(()=>read(target)==='\ufeffx'+note.slice(1),'Exact path lost after candidate cap');
    await key('ctrl+z');await key('ctrl+s');
    await until(()=>read(target)===note,'Target undo failed');
    report.before_exact=count;
    console.log('PASS exact path in second root after',count,'decoys');

    await key('ctrl+shift+f');await key('ctrl+a');logs='';await type('capmarker');
    await until(()=>logs.includes('workspace results hits=10000 files=1 ready=true'),'Result cap');
    report.capped_at=10000;
    console.log('PASS 10003 matches capped at 10000');
    await key('ctrl+shift+h');await key('ctrl+a');await type('oldvalue');
    await key('Tab');await key('ctrl+a');logs='';
    x('type','--delay','15','newvalue');
    const start=performance.now();
    await until(()=>logs.includes('workspace results hits=200 files=100 ready=true'),'Missing hits');
    report.after_typing_ms=+(performance.now()-start).toFixed(1);
    const apply=performance.now();
    x('key','--clearmodifiers','ctrl+Return');
    await until(()=>logs.includes('workspace applied n=100 count=200'),'Missing transaction');
    report.apply_ms=+(performance.now()-apply).toFixed(1);
    verify();
    report.pss_kib=memory(app.pid).pss;
    await key('ctrl+s');
    await until(()=>read(file(0))===original(0).replaceAll('oldvalue','newvalue'),'Missing selected save');
    for(let i=1;i<batch;i++)assert.equal(read(file(i)),original(i));
    await key('ctrl+z');await key('ctrl+s');
    await until(()=>read(file(0))===original(0),'Undo was not a file transaction');
    verify();assert(!report.panic);
    report.staged_files=batch;report.matches=batch*2;report.saved=1;report.undone=1;
    console.log('PASS 100 documents, 200 occurrences, one saved and rolled back');
    console.log('Workspace report',JSON.stringify(report));
}finally{
    if(app&&app.exitCode===null&&!app.signalCode){app.kill();await exited;}
    fs.rmSync(temp,{recursive:true,force:true});
}
