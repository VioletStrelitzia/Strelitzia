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
const env={...process.env,HOME:root,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,XDG_RUNTIME_DIR:root,
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;
const app=spawn(process.env.VIOLET_BINARY||'target/release/violet',[dir,file],{env,stdio:['ignore','ignore','inherit']});
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8'}).trim();
const key=async k=>{x('key','--clearmodifiers',k);await wait(190)};
const type=async s=>{x('type','--delay','20',s);await wait(250)};
try {
    await wait(1600);
    const id=x('search','--onlyvisible','--name','Violet').split('\n')[0];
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
    x('mousemove','--window',id,'85','121','click','3');await wait(200);shot('menu');
    x('mousemove','--window',id,'150','200','click','1');await wait(200);
    await type('needle');shot('folder');
    await key('Return');await key('Home');await type('hit ');await key('ctrl+s');await wait(350);
    assert.equal(fs.readFileSync(other,'utf8'),'not open\nhit needle\n');
    assert.equal(app.exitCode,null);
    console.log('PASS large occurrence, undo, unsaved buffer search, quick open, scoped folder search');
} finally { if(app.exitCode===null)app.kill(); }
