// Exercise exit and recovery in a private Xvfb session and temporary XDG state.
import {execFileSync,spawn} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root=fs.mkdtempSync(path.resolve('target/qa/session-'));
console.log('Session check',root);
const dir=path.join(root,'work'), state=path.join(root,'violet');
fs.mkdirSync(dir);fs.mkdirSync(state);
const a=path.join(dir,'first.txt'), b=path.join(dir,'second.txt');
fs.writeFileSync(a,'甲乙丙\n');fs.writeFileSync(b,'other\n');
fs.writeFileSync(path.join(state,'settings.toml'),'restore_session = true\n');
const env={...process.env,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,XDG_RUNTIME_DIR:root,
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',VIOLET_TRACE:'1'};
delete env.WAYLAND_DISPLAY;
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8'}).trim();
const key=async k=>{x('key','--clearmodifiers',k);await wait(210)};
let app,logs;
const count=()=> (logs.match(/buffer ready/g)||[]).length;
async function launch(args,expected){
    logs='';app=spawn(path.resolve(process.env.VIOLET_BINARY||'target/release/violet'),args,{env,cwd:dir});
    for(const stream of [app.stdout,app.stderr])stream.on('data',b=>logs+=b);
    for(let i=0;i<100 && (count()<expected || !logs.includes('window drawn')) && app.exitCode===null;i++)await wait(70);
    assert(logs.includes('window drawn'),logs.slice(-700));
    await wait(450);
    assert.equal(count(),expected,logs.slice(-700));
    x('windowfocus',x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0]);
}
async function stop(crash=false){
    if(crash)app.kill('SIGKILL');else await key('ctrl+q');
    for(let i=0;i<50 && app.exitCode===null && !app.signalCode;i++)await wait(60);
    if(!crash)assert.equal(app.exitCode,0,logs.slice(-500));
}
try {
    await launch([dir,a,b],2);
    // A slow software renderer can coalesce simulated keystrokes during
    // startup. Paste once and assert which tab the session actually saves.
    await key('ctrl+p');
    execFileSync('xclip',['-selection','clipboard','-i'],{input:'first.txt',stdio:['pipe','ignore','ignore']});
    await key('ctrl+v');await wait(350);await key('Return');
    await key('ctrl+Home');await key('Right');await stop();
    const session=path.join(state,'session-v1.toml');
    const saved=fs.readFileSync(session,'utf8');
    assert(saved.includes('active = '+JSON.stringify(a)),saved);
    assert(saved.includes(a)&&saved.includes(b)&&!saved.includes('甲乙丙'));
    assert.equal(fs.statSync(session).mode&0o077,0);
    await launch([],1);
    await key('x');await key('ctrl+s');await wait(250);
    assert.equal(fs.readFileSync(a,'utf8'),'甲x乙丙\n');
    fs.writeFileSync(b,'external\n');await wait(300);assert.equal(count(),1);
    await key('ctrl+Tab');await wait(400);assert.equal(count(),2);
    await key('ctrl+Home');await key('y');await key('ctrl+Tab');await key('ctrl+Tab');
    await key('ctrl+z');await key('ctrl+s');await wait(350);
    assert.equal(fs.readFileSync(b,'utf8'),'external\n');
    await key('ctrl+Home');await key('z');await wait(2600);await stop(true);
    await launch([],1);await key('ctrl+s');await wait(450);
    assert.equal(fs.readFileSync(b,'utf8'),'zexternal\n');await stop();
    await launch([a],1);await key('ctrl+Home');await key('w');await key('ctrl+s');await wait(350);
    assert.equal(fs.readFileSync(a,'utf8'),'w甲x乙丙\n');await stop();
    console.log('PASS session, lazy tabs, Unicode caret, undo, external rewrite, draft priority, explicit file');

    await launch([dir,a,b],2);
    await key('ctrl+shift+i');await key('ctrl+backslash');await key('ctrl+Tab');await wait(300);
    await stop();
    const split=fs.readFileSync(session,'utf8');
    assert(split.includes('pinned = true')&&split.includes('[split]'),split);
    await launch([],2);
    assert(logs.includes('split restored'),logs.slice(-600));
    await key('ctrl+shift+backslash');await key('ctrl+w');await key('ctrl+shift+y');
    await wait(350);assert.equal(count(),3);
    await stop();
    console.log('PASS pin, split with two files, close and reopen');
    const first=path.join(dir,'one.md'), second=path.join(dir,'two.markdown');
    for (const file of [first,second]) fs.writeFileSync(file,'# sample\n');
    fs.writeFileSync(path.join(state,'settings.toml'),'restore_session = false\n');
    await launch([first,second],2);
    for (const k of ['ctrl+shift+e','ctrl+Tab','x','ctrl+s','alt+Left','y','ctrl+s']) await key(k);
    await stop();
    for (const file of [first,second]) assert.equal(fs.readFileSync(file,'utf8'),'# sample\n');
    await launch([first],1);
    await key('x');await key('ctrl+s');await wait(300);
    assert.equal(fs.readFileSync(first,'utf8'),'# sample\n');
    await key('ctrl+shift+e');await stop();
    await launch([second],1);
    await key('ctrl+Home');await key('z');await key('ctrl+s');await wait(300);await stop();
    assert.equal(fs.readFileSync(second,'utf8'),'z# sample\n');
    console.log('PASS Markdown reading and live preview across tabs, history and restart');
    const table=path.join(dir,'restore.tsv');
    fs.writeFileSync(table,'x\ty\n甲\t乙\n');
    fs.writeFileSync(path.join(state,'settings.toml'),'restore_session = true\n');
    await launch([table],1);
    await key('ctrl+End');await stop();
    await launch([],1);
    assert(logs.includes('data viewport rows=2'),logs.slice(-600));
    await key('ctrl+c');
    assert.equal(execFileSync('xclip',['-selection','clipboard','-o'],{encoding:'utf8',timeout:2500}),'乙');
    await key('ctrl+e');await stop();
    await launch([],1);
    assert(!logs.includes('data viewport'));
    await key('ctrl+Home');await key('z');await key('ctrl+s');await wait(350);
    assert.equal(fs.readFileSync(table,'utf8'),'zx\ty\n甲\t乙\n');
    await stop();
    console.log('PASS table selection and explicit source mode across restart');
    await launch([table],1);
    await key('ctrl+End');await key('Return');await key('x');await key('Return');
    await wait(2500);
    assert.equal(fs.readFileSync(table,'utf8'),'zx\ty\n甲\t乙\n');
    await stop(true);
    await launch([table],1);
    await key('ctrl+End');await key('ctrl+c');
    assert.equal(execFileSync('xclip',['-selection','clipboard','-o'],{encoding:'utf8',timeout:2500}),'x');
    await key('ctrl+s');await wait(400);
    assert.equal(fs.readFileSync(table,'utf8'),'zx\ty\n甲\tx\n');
    await stop();
    console.log('PASS explicit table open indexes the recovered draft instead of stale disk contents');
} finally {if(app?.exitCode===null&&!app.signalCode)app.kill()}
