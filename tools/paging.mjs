import {execFileSync,spawn} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root=fs.mkdtempSync(path.resolve('target/qa/pages-'));
const file=path.join(root,'Test.log');
const fd=fs.openSync(file,'wx');
fs.ftruncateSync(fd,2**30);
for(let i=0;i<5;i++) fs.writeSync(fd,Buffer.from(`Page ${i+1}    中文\r\n`.repeat(65536)),0,1<<20,i<<20);
fs.closeSync(fd);
const env={...process.env,XDG_RUNTIME_DIR:root,XDG_STATE_HOME:root,XDG_CONFIG_HOME:root,VIOLET_TRACE:'1',VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;
const app=spawn(process.env.VIOLET_BINARY||'target/release/violet',[file],{env});
let log='';
for(const s of [app.stdout,app.stderr])s.on('data',b=>log+=b.toString().replace(/\x1b\[[\d;]*m/g,''));
const x=(...a)=>execFileSync('xdotool',a,{encoding:'utf8'}).trim();
try {
    await wait(1100);
    const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
    x('windowfocus',id);
    const shot=async name=>{await wait(300);assert.equal(app.exitCode,null);execFileSync('import',['-window',id,path.join(root,name+'.png')]);};
    const key=async k=>{x('key','--clearmodifiers',k);await wait(280);};
    assert(!log.includes('page requested'));
    await key('ctrl+End');
    x('mousemove','--window',id,'780','450','click','5');await shot('scroll');
    assert.match(log,/page joined offset=1048576 first=0/);
    x('click','--repeat','17','--delay','30','5');await shot('crossed');
    await key('alt+Page_Up');await key('alt+Page_Down');
    assert.match(log,/page hit offset=1048576/);
    await key('alt+Page_Down');await key('alt+Page_Down');await shot('page4');
    assert.match(log,/page joined offset=3145728 first=58254/);
    fs.truncateSync(file,1024);
    await wait(500);await key('ctrl+alt+r');await shot('changed');
    assert.match(log,/page requested offset=1048576 jump=false/);
    console.log('PASS continuous scroll, page reuse and eviction');
}finally{
    app.kill();console.log(root,log.split('\n').filter(s=>s.includes('page ')));
}
