// Run only on a fresh Xvfb display. All edits target disposable fixture copies.
import { execFileSync, spawn } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

if (!process.env.DISPLAY || !process.env.XAUTHORITY?.includes('xvfb-run')) throw Error('Requires xvfb-run');
const qa = path.resolve('target/qa');
const tmp = fs.mkdtempSync(path.join(qa,'test-'));
console.log('Workspace screenshots',tmp);
const dir = path.join(tmp,'Research');
fs.cpSync('docs/example',dir,{recursive:true});
const file = path.join(dir,'Gradient descent.md');
const config=path.join(tmp,'violet');
fs.mkdirSync(config);
fs.writeFileSync(path.join(config,'settings.toml'),'theme = "dark"\n');
const env={...process.env,XDG_CONFIG_HOME:tmp,XDG_STATE_HOME:tmp,XDG_RUNTIME_DIR:tmp,VIOLET_TRACE:'1',VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',RUST_BACKTRACE:'1'};
delete env.WAYLAND_DISPLAY;
const exe=path.resolve(process.env.VIOLET_BINARY||'target/release/violet');
const startup=(args)=>spawn(exe,args,{env,stdio:['ignore','inherit','inherit']});
let app=startup([dir,file]);
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',stdio:['ignore','pipe','pipe']}).trim();
let id;
async function shot(name){await sleep(550);assert.equal(app.exitCode,null);execFileSync('import',['-window',id,path.join(tmp,name+'.png')]);}
async function key(k){x('key','--clearmodifiers',k);await sleep(180);}
async function untilWritten(test,message) {
    for(let i=0;i<300;i++) {
        assert.equal(app.exitCode,null);
        if(test())return;
        await sleep(20);
    }
    await shot('save-timeout');
    throw Error(message);
}
// Observe actual atomic replacement before checking bytes on a busy disk.
// Never retry the keystroke, which would hide dropped save requests.
async function save(file) {
    const before=fs.statSync(file).ino;
    await key('ctrl+s');
    await untilWritten(()=>fs.statSync(file).ino!==before,'No atomic replacement for '+path.basename(file));
}
try {
    const source=path.join(dir,'train.py');
    for(let i=0;i<100 && app.exitCode==null;i++){
        try{id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];if(id)break;}catch{}
        await sleep(100);
    }
    if(!id)throw Error('No Violet window');
    x('windowfocus',id);
    await sleep(900);
    console.log('Visible',id,x('getwindowgeometry',id),fs.readFileSync('/proc/'+app.pid+'/smaps_rollup','utf8').match(/^(Rss|Pss|Private_Dirty):.*$/gm));
    await shot('live');
    await key('ctrl+shift+b');await key('ctrl+2');await key('ctrl+1');
    await key('ctrl+shift+e');await key('ctrl+alt+t');await shot('reading');
    await key('ctrl+e');await key('ctrl+backslash');await key('ctrl+p');x('type','--delay','40','train.py:6');await shot('quick');
    await key('Return');await shot('split');
    await key('ctrl+End');x('type','--delay','30','# violet smoke');await save(source);
    await shot('edited');
    assert.match(fs.readFileSync(path.join(dir,'train.py'),'utf8'),/# violet smoke/);
    await key('ctrl+f');x('type','--delay','25','gradient');await shot('find');await key('Escape');
    const original=fs.readFileSync(source,'utf8');
    await key('ctrl+h');await key('ctrl+a');x('type','--delay','20','gradient');await sleep(400);await key('Tab');x('type','--delay','20','slope');await key('ctrl+Return');await save(source);
    assert.equal(fs.readFileSync(source,'utf8'),original.replaceAll('gradient','slope'));
    await key('ctrl+z');await save(source);assert.equal(fs.readFileSync(source,'utf8'),original);
    await key('alt+Left');await key('ctrl+End');x('type','--delay','20','navigation');await save(file);
    assert.ok(fs.readFileSync(file,'utf8').endsWith('navigation'));
    await key('alt+Right');await key('ctrl+shift+f');x('type','--delay','20','learning_rate');await shot('search');await key('Escape');
    // A whole-word replacement must leave learning_rate intact, including after undo.
    await key('ctrl+Home');await key('ctrl+h');await key('ctrl+a');x('type','--delay','30','RATE');
    await key('alt+c');await key('Tab');await key('alt+w');x('type','--delay','20','speed');
    await key('ctrl+Return');await save(source);
    assert.equal(fs.readFileSync(source,'utf8'),original.replace(/\brate\b/g,'speed'));
    await key('ctrl+z');await save(source);
    assert.equal(fs.readFileSync(source,'utf8'),original);
    // xdotool adds Alt for the F3 keysym on Xvfb. Use the physical F3 keycode.
    const f3 = '69';
    await key('ctrl+Home');await key(f3);await key(`shift+${f3}`);x('type','z');
    await save(source);
    assert.equal(fs.readFileSync(source,'utf8'),original.replace('train(5, rate,','train(5, z,'));
    await key('ctrl+z');await save(source);
    assert.equal(fs.readFileSync(source,'utf8'),original);
    console.log('PASS whole-word case folding, find navigation and undo');
    // A reload can keep both the revision number and every old byte offset valid.
    await key('ctrl+Home');await key('ctrl+h');await key('Tab');x('type','wrong');
    const external=original.replace(/\brate\b/g,'cost');
    fs.writeFileSync(source,external);await sleep(800);
    await key('ctrl+Return');await key('Escape');await key('ctrl+Home');x('type','# ');
    await save(source);
    assert.equal(fs.readFileSync(source,'utf8'),'# '+external);
    console.log('PASS stale replacement blocked after reload');
    const saved=fs.readFileSync(source,'utf8');
    await key('ctrl+End');x('type','--delay','25',' recovery');
    await untilWritten(()=>fs.readdirSync(config).some(n=>n.endsWith('.draft') &&
        fs.readFileSync(path.join(config,n),'utf8').endsWith(saved+' recovery')),'Recovery draft missing or stale');
    assert.equal(fs.readFileSync(source,'utf8'),saved);
    app.kill('SIGKILL');await sleep(450);
    app=startup([source]);await sleep(1600);
    id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];x('windowfocus',id);
    await save(source);
    assert.match(fs.readFileSync(source,'utf8'),/# violet smoke recovery/);
    await key('ctrl+End');x('type','--delay','20',' local');
    fs.writeFileSync(source,'external change\n');await sleep(450);
    await key('ctrl+s');await shot('conflict');
    assert.equal(fs.readFileSync(source,'utf8'),'external change\n');
    await key('Escape');await key('ctrl+z');await key('ctrl+z');
    console.log('PASS native edit, navigation, replace all, undo, save, crash recovery and conflict protection');
} finally { if(app.exitCode==null)app.kill(); }
