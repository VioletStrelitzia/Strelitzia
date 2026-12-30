// Check that the optimized Linux build can discard and replace its own
// catalog, without changing the user's fonts, preferences or cache.
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import fs from 'node:fs';
import path from 'node:path';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root=fs.mkdtempSync(path.resolve('target/qa/font-index-'));
const dir=path.join(root,'faces'), state=path.join(root,'work');
fs.mkdirSync(dir);fs.mkdirSync(state);
for(let i=0;i<66;i++)fs.copyFileSync('assets/fonts/VioletUISC-Regular.otf',path.join(dir,i+'.otf'));
const config=path.join(root,'fonts.conf');
fs.writeFileSync(config,'<fontconfig><dir>'+dir+'</dir><cachedir>'+root+'/fc</cachedir></fontconfig>');
const catalog=path.join(root,'cache/violet/font-catalog-v1');
const env={...process.env,HOME:root,XDG_RUNTIME_DIR:root,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,
    VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',VIOLET_TRACE:'1',
    VIOLET_FONT_CACHE:path.join(root,'cache'),FONTCONFIG_FILE:config};
delete env.WAYLAND_DISPLAY;
const sample=async () => {
    const p=spawn(process.env.VIOLET_BINARY||'target/release/violet',[state],{env});
    let log='';
    for (const stream of [p.stdout,p.stderr])stream.on('data',b=>log+=b);
    try{
        for(let i=0;i<120&&!log.includes('window drawn')&&p.exitCode===null;i++)await wait(50);
        assert(log.includes('window drawn')&&p.exitCode===null,log.slice(-700));
        assert(!log.includes('panicked'));
    }finally{
        if(p.exitCode===null&&!p.signalCode){const end=once(p,'exit');p.kill();await end;}
    }
};
await sample();
const info=fs.statSync(catalog,{bigint:true}), bytes=fs.readFileSync(catalog);
assert(bytes.length>8&&bytes.length<4<<20);
assert.equal(info.mode&0o777n,0o600n);
await sample();assert.equal(fs.statSync(catalog,{bigint:true}).ino,info.ino);
assert.equal(fs.statSync(catalog,{bigint:true}).mtimeNs,info.mtimeNs);
console.log('PASS warm catalog is reused without rewriting');
fs.writeFileSync(catalog,bytes.subarray(0,24));
await sample();assert.deepEqual(fs.readFileSync(catalog),bytes);
const changed=Buffer.from(bytes);changed[55]^=1;fs.writeFileSync(catalog,changed);
await sample();assert.deepEqual(fs.readFileSync(catalog),bytes);
console.log('PASS truncated and damaged catalogs rebuild from configured font files');
const face=path.join(dir,'4.otf');
fs.utimesSync(face,1234,1234);await sample();
const replaced=fs.readFileSync(catalog);
assert(!replaced.equals(bytes));
fs.renameSync(face,path.join(dir,'changed.otf'));await sample();
assert(!fs.readFileSync(catalog).equals(replaced));
console.log('PASS modified and renamed fonts invalidate cached metadata');
env.VIOLET_FONT_CACHE='0';fs.writeFileSync(catalog,'bad');
await sample();assert.equal(fs.readFileSync(catalog,'utf8'),'bad');
env.VIOLET_FONT_CACHE=path.join(root,'faces/1.otf');
await sample();
console.log('PASS optional cache can be disabled or unavailable');
