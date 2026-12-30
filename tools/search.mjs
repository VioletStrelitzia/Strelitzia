// Exercise the real key handlers using disposable documents on an isolated display.
import {execFileSync,spawn} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root=fs.mkdtempSync(path.resolve('target/qa/search-'));
const dir=path.join(root,'Workspace'), sub=path.join(dir,'Subfolder');
fs.mkdirSync(sub,{recursive:true});
const file=path.join(dir,'large.txt'), other=path.join(sub,'other.txt');
const gap='0123456789abcde\n'.repeat(196608);
const initial=`needle before\n${gap}needle after\n`;
fs.writeFileSync(file,initial);
fs.writeFileSync(other,'not open\nneedle\n');
const env={...process.env,VIOLET_TRACE:'1',HOME:root,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,XDG_RUNTIME_DIR:root,
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;
const app=spawn(process.env.VIOLET_BINARY||'target/release/violet',[dir,file],{env,stdio:['ignore','pipe','pipe']});
let log='';
for(const stream of [app.stdout,app.stderr])stream.on('data',s=>log+=s.toString().replace(/\x1b\[[\d;]*m/g,''));
async function until(check,name) {
    for(let i=0;i<250 && app.exitCode===null;i++) {
        if(check())return;
        await wait(20);
    }
    assert.fail(name+' in '+root+'\n'+log.slice(-900));
}
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8'}).trim();
const key=async k=>{x('key','--clearmodifiers',k);await wait(190)};
const type=async s=>{x('type','--delay','20',s);await wait(250)};
try {
    await wait(1600);
    const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
    x('windowfocus',id);
    const shot=name=>execFileSync('import',['-window',id,path.join(root,name+'.png')]);
    console.log('Search images',root);
    await key('ctrl+Home'); await key('ctrl+d'); await key('ctrl+d');
    await type('x'); await key('ctrl+s'); await wait(350);
    assert.equal(fs.readFileSync(file,'utf8')===initial.replaceAll('needle','x'),true,'large multi-edit');
    await key('ctrl+z'); await key('ctrl+s'); await wait(350);
    assert.equal(fs.readFileSync(file,'utf8')===initial,true,'undo multi-edit');
    await key('Escape'); await key('ctrl+End');await type('onlyInBuffer');
    await key('ctrl+p'); await type('other.txt'); await key('Return');
    await key('ctrl+alt+f'); await type('onlyInBuffer');shot('open');await key('Return');
    await key('Home');await type('found ');await key('ctrl+s');await wait(400);
    assert(fs.readFileSync(file,'utf8').endsWith('found onlyInBuffer'));
    await key('ctrl+p');await type('large.txt');shot('quick');await key('Escape');
    await key('ctrl+1');
    x('mousemove','--window',id,'85','121','click','3');await wait(200);shot('menu');
    x('mousemove','--window',id,'150','200','click','1');await wait(200);
    await type('needle');shot('folder');
    await key('Return');await key('Home');await type('hit ');await key('ctrl+s');await wait(350);
    assert.equal(fs.readFileSync(other,'utf8'),'not open\nhit needle\n');
    // A switch to replacement keeps the folder. A global search resets it.
    log='';
    await key('ctrl+shift+h');await key('ctrl+a');await type('needle');
    await key('Tab');await type('local');
    await until(()=>log.includes('workspace results hits=1 files=1 ready=true'),'folder scope lost');
    await key('ctrl+Return');
    await until(()=>log.includes('workspace applied n=1 count=1'),'folder-only replacement');
    assert.equal(fs.readFileSync(other,'utf8'),'not open\nhit needle\n');
    await key('ctrl+s');
    await until(()=>fs.readFileSync(other,'utf8')==='not open\nhit local\n','manual save folder');
    assert.equal(fs.readFileSync(file,'utf8'),initial+'found onlyInBuffer');
    await key('ctrl+z');await key('ctrl+s');await wait(200);
    await key('ctrl+shift+f');await key('Escape');log='';
    // The first and second hits on a single line must toggle independently.
    const a=path.join(dir,'a.md'),b=path.join(dir,'b.md');
    const a0='\ufeff🦀 纸 cat8 cat7\r\n',b0='cat9 🦀\n';
    fs.writeFileSync(a,a0);fs.writeFileSync(b,b0);
    const replace=async()=>{
        await key('ctrl+shift+h');await key('ctrl+a');await type('cat');
        await key('Tab');await key('ctrl+a');await type('snow');
        await until(()=>log.includes('workspace results hits=3 files=2 ready=true'),'expected three matches');
    };
    await replace();
    shot('review');
    // Move to the middle match. With either traversal order one a.md hit
    // and the b.md hit remain selected.
    await key('Down');await key('alt+x');await key('ctrl+Return');
    await until(()=>log.includes('workspace applied n=2 count=2'),'two-buffer commit');
    assert.equal(fs.readFileSync(a,'utf8'),a0);assert.equal(fs.readFileSync(b,'utf8'),b0);
    await key('ctrl+s');await until(()=>fs.readFileSync(a,'utf8').includes('snow'),'save first');
    assert([a0.replace('cat7','snow7'),a0.replace('cat8','snow8')].includes(fs.readFileSync(a,'utf8')));
    assert.equal(fs.readFileSync(b,'utf8'),b0);
    await key('ctrl+z');await key('ctrl+s');await until(()=>fs.readFileSync(a,'utf8')===a0,'undo first');
    await key('ctrl+Tab');await key('ctrl+s');
    await until(()=>fs.readFileSync(b,'utf8')===b0.replace('cat','snow'),'save second');
    await key('ctrl+z');await key('ctrl+s');
    await until(()=>fs.readFileSync(b,'utf8')===b0,'undo second');
    // Captures, include/exclude globs and whole-file toggles use the same staging path.
    log='';
    await key('ctrl+shift+h');await key('ctrl+a');await type('cat([0-9])');
    await key('alt+r');await key('Tab');await key('ctrl+a');await type('red$1');
    await key('alt+i');await type('*.md');await key('alt+e');await type('b.md');
    await until(()=>log.includes('workspace results hits=2 files=1 ready=true'),'filtered regex');
    await key('alt+shift+x');await key('ctrl+Return');await wait(280);
    assert(!log.includes('workspace applied'));
    await key('alt+shift+x');await key('ctrl+Return');
    await until(()=>log.includes('workspace applied n=1 count=2'),'file-level selection');
    assert.equal(fs.readFileSync(a,'utf8'),a0);
    await key('ctrl+s');await until(()=>fs.readFileSync(a,'utf8')===a0.replaceAll('cat','red'),'captures');
    await key('ctrl+z');await key('ctrl+s');await until(()=>fs.readFileSync(a,'utf8')===a0,'one undo for two hits');
    assert.equal(fs.readFileSync(b,'utf8'),b0);
    await key('ctrl+shift+f');await key('alt+r');await key('alt+e');await key('ctrl+a');await key('BackSpace');
    await key('Escape');log='';
    await replace();fs.writeFileSync(b,'external edit\n');
    await key('ctrl+Return');await wait(800);
    assert(!log.includes('workspace applied'));
    await key('Escape');await key('ctrl+p');await type('a.md');await key('Return');await key('ctrl+s');await wait(300);
    assert.equal(fs.readFileSync(a,'utf8'),a0);
    assert.equal(fs.readFileSync(b,'utf8'),'external edit\n');
    console.log('PASS persistent results, single-hit selection, staged edits, save, undo, disk conflict');
    assert.equal(app.exitCode,null);
    console.log('PASS large occurrence, undo, unsaved buffer search, quick open, scoped folder search');
} finally { if(app.exitCode===null)app.kill(); }

// Reopen two staged changes after abrupt process termination. All paths
// are below one new directory, including the private recovery journal.
const session=path.join(root,'recovery'),work=path.join(session,'workspace');
fs.mkdirSync(work,{recursive:true});
const journal=path.join(session,'violet');
const files=['left.md','right.txt'].map(n=>path.join(work,n));
const originals=['\ufeff一 oldword 🪶\r\n','two oldword oldword\n'];
files.forEach((file,i)=>fs.writeFileSync(file,originals[i]));
const binary=path.resolve(process.env.VIOLET_BINARY||'target/release/violet');
const privateEnv={...env,HOME:session,XDG_RUNTIME_DIR:session,XDG_STATE_HOME:session,XDG_CONFIG_HOME:session};
const checkDisk=()=>{
    for(const [i,file] of files.entries())assert.equal(fs.readFileSync(file,'utf8'),originals[i]);
};
const draftCount=()=>fs.existsSync(journal)?fs.readdirSync(journal).filter(n=>n.endsWith('.draft')).length:0;
for(const recovery of [false,true]){
    await wait(330);
    const p=spawn(binary,recovery?[]:[work],{env:privateEnv,cwd:work});
    let events='';
    for(const s of [p.stdout,p.stderr])s.on('data',b=>events+=b.toString().replace(/\x1b\[[\d;]*m/g,''));
    async function ready(test,msg){
        for(let i=0;i<320&&p.exitCode===null;i++){
            if(test())return;
            await wait(25);
        }
        assert.fail(msg+'\n'+events.slice(-800));
    }
    const exited=new Promise(resolve=>p.once('exit',resolve));
    try{
        await ready(()=>events.includes('window drawn'),'missing window');await wait(550);
        const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        x('windowfocus',id);
        if(!recovery){
            await key('ctrl+shift+h');await type('oldword');await key('Tab');await type('newword');
            await ready(()=>events.includes('workspace results hits=3 files=2 ready=true'),'missing matches');
            await key('ctrl+Return');
            await ready(()=>events.includes('workspace applied n=2 count=3'),'lost batch');
            await ready(()=>draftCount()===2,'recovery journals missing');
            checkDisk();p.kill('SIGKILL');await exited;
        }else{
            checkDisk();
            for(let i=0;i<files.length;i++){
                await key('ctrl+p');await type(path.basename(files[i]));await key('Return');await wait(300);
                await key('ctrl+s');
                await ready(()=>fs.readFileSync(files[i],'utf8')===originals[i].replaceAll('oldword','newword'),'missing recovered edits');
            }
            await ready(()=>draftCount()===0,'draft survived confirmed save');
            console.log('PASS staged batch survives SIGKILL and manual per-file saves after restart');
        }
    }finally{
        if(p.exitCode===null&&!p.signalCode)p.kill();
        await exited;
    }
}
