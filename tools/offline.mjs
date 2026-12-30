// Exercise real Lite module installation, activation and save/undo through
// the same window. The test transport is an isolated local sftp-server.
import {spawn,spawnSync,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';
import {tmpdir} from 'node:os';
assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const exe=path.resolve(process.env.VIOLET_BINARY||'dist/violet-lite');
const mods=path.resolve(process.env.VIOLET_MODULES||'dist/modules');
const base=fs.mkdtempSync(path.resolve('target/qa/offline-'));
const server=path.resolve(process.env.VIOLET_TEST_SFTP||'target/qa/sftp/usr/lib/openssh/sftp-server');
const remote=fs.mkdtempSync(path.join(tmpdir(),'violet-sftp-'));
console.log('Module checks',base);
fs.accessSync(server,fs.constants.X_OK);
const env={...process.env,HOME:base,XDG_RUNTIME_DIR:base,XDG_CONFIG_HOME:base,XDG_STATE_HOME:base,VIOLET_TRACE:'1',
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',PATH:base+':'+process.env.PATH};
delete env.WAYLAND_DISPLAY;
const ctl=(...args)=>spawnSync(exe,args,{cwd:base,env,encoding:'utf8',timeout:7000});
const status=()=>ctl('--modules').stdout.trim();
const ssh=path.join(mods,'ssh.vmod'),trace=path.join(mods,'trajectory.vmod');
const original=fs.readFileSync('docs/traces/rollout.jsonl','utf8'), file=path.join(base,'log.jsonl');
fs.writeFileSync(file,original);
const incoming=path.join(remote,'testremote.txt');
fs.writeFileSync(incoming,'\ufeffhello 🪶\r\n');
const corrupt=path.join(base,'trajectory.vmod');
const bad=fs.readFileSync(trace);
bad[bad.length-1]^=1;fs.writeFileSync(corrupt,bad);
fs.writeFileSync(path.join(base,'ssh'),'#!/bin/sh\ncase "$*" in *" -- fixture sftp") exec "' + server + '";; *) exit 1;; esac\n',{mode:0o700});
assert.match(status(),/Lite.*trajectory=Not installed.*ssh=Not installed/);
assert.notEqual(ctl('--install-module','trajectory',ssh).status,0);
assert.notEqual(ctl('--install-module','trajectory',corrupt).status,0);
assert.equal(ctl('--install-module','ssh',ssh).status,0);
assert.match(status(),/trajectory=Not installed.*ssh=Installed/);
assert.equal(ctl('--disable-module','ssh').status,0);
assert.match(status(),/trajectory=Not installed.*ssh=Disabled/);
assert.equal(ctl('--enable-module','ssh').status,0);
assert.match(status(),/trajectory=Not installed.*ssh=Installed/);
const releaseFolder=path.join(base,'violet/modules',status().split(' ')[1]);
const prior=path.join(base,'violet/modules','0.1.2');
fs.mkdirSync(prior,{recursive:true});
const valid=fs.readdirSync(releaseFolder)[0];
fs.copyFileSync(path.join(releaseFolder,valid),path.join(prior,valid));
assert.equal(ctl('--uninstall-module','ssh').status,0);
assert.match(status(),/trajectory=Not installed.*ssh=Not installed/);
assert(fs.readFileSync(path.join(prior,valid)).equals(fs.readFileSync(ssh)));
const linked=path.join(base,'linked.vmod');
fs.symlinkSync(trace,linked);
assert.notEqual(ctl('--install-module','trajectory',linked).status,0);
console.log('PASS old version directory ignored, symlink rejected');
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:3000}).trim();
const key=async k=>{x('key','--clearmodifiers',k);await wait(175)};
const paste=async value=>{
    execFileSync('xclip',['-selection','clipboard','-i'],{input:value,stdio:['pipe','ignore','ignore']});
    await key('ctrl+v');
};
const child=spawn(exe,[file],{env,cwd:base});
let log='';
for(const stream of [child.stderr,child.stdout])stream.on('data',s=>log+=s.toString().replace(/\x1b\[[\d;]*m/g,''));
async function until(fn,title){
    for(let i=0;i<300&&child.exitCode===null&&!log.includes('panicked');i++){
        if(fn())return;await wait(35)
    }
    assert.fail(title+'\n'+log.slice(-900));
}
try{
    await until(()=>log.includes('editor ready'),'Lite was not ready');
    const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
    x('windowfocus',id);
    const shot=tag=>execFileSync('import',['-window',id,path.join(base,tag+'.png')]);
    assert(!log.includes('trajectory viewport'));
    // An actual unsaved source change must survive installing the reader.
    await key('ctrl+Home');await key('space');
    const state=path.join(base,'violet');
    const journal=()=>fs.readdirSync(state).find(n=>n.endsWith('.draft'));
    await until(()=>journal()&&fs.readFileSync(path.join(state,journal()),'utf8').endsWith(' '+original),'No recovery snapshot');
    const preserved=fs.readFileSync(path.join(state,journal()));
    await key('ctrl+alt+1');await paste(trace);await key('Return');
    await until(()=>log.includes('trajectory viewport rows=5'),'Reader was not mounted on the existing tab');
    await wait(160);shot('trace');
    assert.deepEqual(fs.readFileSync(path.join(state,journal())),preserved);
    assert.equal(fs.readFileSync(file,'utf8'),original);
    await key('ctrl+s');
    await until(()=>fs.readFileSync(file,'utf8')===' '+original,'Mounted snapshot lost');
    await key('ctrl+z');await key('ctrl+s');
    await until(()=>fs.readFileSync(file,'utf8')===original,'Pre-install undo lost');
    await wait(220);
    console.log('PASS pre-install unsaved buffer, draft and undo retained');
    await key('End');await key('Return');await key('ctrl+a');await paste('第一行\n积分 "x"');
    await key('ctrl+Return');await wait(140);
    assert.equal(fs.readFileSync(file,'utf8'),original);
    await key('ctrl+s');
    const expected=original.replace('07:00 到 09:00，北岸升温 0.7 °C。','第一行\\n积分 \\"x\\"');
    assert.notEqual(expected,original);
    await until(()=>fs.readFileSync(file,'utf8')===expected,'Target field not saved');
    await key('ctrl+z');await key('ctrl+s');
    await until(()=>fs.readFileSync(file,'utf8')===original,'Undo failed');
    assert.match(status(),/trajectory=Installed.*ssh=Not installed/);
    console.log('PASS same-window trajectory install, exact edit and undo');
    await key('ctrl+alt+2');await paste(ssh);await key('Return');
    await until(()=>/module change name="?ssh"? install=true ok=true/.test(log),'SSH activation');
    assert.match(status(),/trajectory=Installed.*ssh=Installed/);
    await wait(180);shot('both');
    await key('ctrl+alt+o');await key('ctrl+a');await paste('ssh://fixture'+remote);await key('Return');await wait(350);
    await key('ctrl+p');await paste('testremote.txt');await wait(430);await key('Return');
    await until(()=>(log.match(/buffer ready/g)??[]).length>=2,'SFTP open');
    await key('ctrl+Home');await key('x');await key('ctrl+s');
    await until(()=>fs.readFileSync(incoming,'utf8')==='\ufeffxhello 🪶\r\n','SFTP save');
    await key('ctrl+z');await key('ctrl+s');
    await until(()=>fs.readFileSync(incoming,'utf8')==='\ufeffhello 🪶\r\n','SFTP undo');
    console.log('PASS same-window SSH activation, local SFTP load/save/undo');
    await key('ctrl+shift+m');await wait(240);
    x('mousemove','--window',id,'252','133','click','1');await wait(480);
    assert.match(status(),/trajectory=Disabled.*ssh=Installed/);
    x('mousemove','--window',id,'252','133','click','1');await wait(480);
    assert.match(status(),/trajectory=Installed.*ssh=Installed/);
    const before=log.length;
    x('mousemove','--window',id,'288','133','click','1');await wait(500);
    await until(()=>log.slice(before).includes('install=false ok=true'),'deferred unload');
    await key('ctrl+q');

    for(let i=0;i<90&&child.exitCode===null;i++)await wait(60);
    assert.equal(child.exitCode,0);
    assert.match(status(),/trajectory=Not installed.*ssh=Installed/);
    const store=path.join(base,'violet/modules',status().split(' ')[1]);
    const items=fs.readdirSync(store);
    assert.equal(items.length,1);
    fs.writeFileSync(path.join(store,items[0]),bad);
    assert.match(status(),/ssh=Invalid/);
    assert.notEqual(ctl('--enable-module','ssh').status,0);
    assert.notEqual(ctl('--install-module','ssh',corrupt).status,0);
    assert.equal(ctl('--install-module','ssh',ssh).status,0);
    assert.match(status(),/ssh=Installed/);
    console.log('PASS mismatched modules, disable/enable, corruption, removal on restart and reinstall');
}finally{
    fs.writeFileSync(path.join(base,'checks.log'),log);
    if(child.exitCode===null&&!child.signalCode){
        try{execFileSync('import',['-window','root',path.join(base,'failure.png')])}catch{}
        const done=once(child,'exit');child.kill();await done;
    }
    fs.rmSync(remote,{recursive:true});
}
