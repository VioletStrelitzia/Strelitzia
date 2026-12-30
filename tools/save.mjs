// Exercise the real writer between rename and directory sync. strace delays
// only this child and its threads. No user files, mounts or clocks are changed.
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';

assert(process.env.DISPLAY && process.env.XAUTHORITY?.includes('xvfb-run'));
const root = fs.mkdtempSync(path.resolve('target/qa/save-'));
const file = path.join(root, '坐标.txt');
const state = path.join(root, 'violet');
const original = '\ufeff坐标\r\nP';
fs.mkdirSync(state);
fs.writeFileSync(file, original);
const env = {...process.env, XDG_CONFIG_HOME:root, XDG_STATE_HOME:root,
    XDG_RUNTIME_DIR:root, VIOLET_TRACE:'1', VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;
const binary = path.resolve(process.env.VIOLET_BINARY || 'target/release/violet');
const trace = path.join(root,'sync.log');
const child = spawn('strace',['--kill-on-exit','-f','-tt','-e','trace=fsync,rename,renameat,renameat2',
    '-e','inject=fsync:delay_enter=900ms','-o',trace,binary,file],{cwd:root,env});
let log = '';
for (const stream of [child.stdout, child.stderr]) stream.on('data',b=>log+=b.toString());
const x = (...args)=>execFileSync('xdotool',args,{timeout:3000,encoding:'utf8'}).trim();
const keys = (...args)=>x('key','--clearmodifiers','--delay','18',...args);
const read = ()=>fs.readFileSync(file,'utf8');
const draft = ()=>fs.readdirSync(state).find(n=>n.endsWith('.draft'));
const draftEndsWith = text=>{
    const name = draft();
    return name && fs.readFileSync(path.join(state,name),'utf8').endsWith(text);
};
async function until(test, message) {
    const end = performance.now()+8500;
    do {
        if (test()) return;
        if (child.exitCode!==null || child.signalCode) break;
        await wait(12);
    } while (performance.now()<end);
    assert.fail(message+' in '+root+' at '+JSON.stringify(read())+'\n'+log.slice(-500));
}
async function overlap(expected, ...keysToSend) {
    await until(()=>read()===original+expected, 'First snapshot not on disk');
    const start = performance.now();
    keys(...keysToSend);
    assert.ok(performance.now()-start<650, 'Missed the directory sync window');
}
try {
    await until(()=>log.includes('editor ready'), 'Editor unavailable');
    const id = x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
    x('windowfocus',id);
    keys('ctrl+End','a','ctrl+s');
    // Coalesce b and c. An unrequested d must never silently reach the file.
    await overlap('a','b','ctrl+s','c','ctrl+s','ctrl+s','d');
    await until(()=>read()===original+'abc', 'Last requested snapshot not saved');
    await until(()=>draftEndsWith('坐标\r\nPabcd'),'Newer edits were not journaled');
    assert.equal(read(),original+'abc');
    // strace may print non-ASCII path components as octal escapes. The
    // fixture is the only .txt in the private directory.
    const renames = fs.readFileSync(trace,'utf8').split('\n')
        .filter(l=>/\brename(?:at2?)?\(/.test(l) && l.includes('.txt"'));
    assert.equal(renames.length,2,'Redundant intermediate writes');
    console.log('PASS two atomic replacements, latest requested snapshot, newer draft, UTF-8 BOM and CRLF');

    keys('ctrl+s');
    await overlap('abcd','ctrl+z','ctrl+s');
    await until(()=>read()===original+'abc' && !draft(), 'Undo not saved');
    console.log('PASS save, immediate undo and save during directory synchronization');

    // An external edit during directory sync must refresh a clean editor.
    // Verify the next edit is applied on top of those external bytes.
    keys('x','ctrl+s');
    await until(()=>read()===original+'abcx','First replacement missing');
    const loads = ()=>(log.match(/file load finished/g)??[]).length;
    const before = loads();
    fs.writeFileSync(file,original+'abcY');
    await until(()=>loads()>before,'External update missed during directory sync');
    await wait(240);
    keys('ctrl+End','z','ctrl+s');
    await overlap('abcYz','y','ctrl+s');
    console.log('PASS external update during directory sync refreshes a clean editor');

    // A queued save must check its fingerprint against the previous
    // successful write. The second external edit must survive.
    fs.writeFileSync(file,'external\r\n');
    await until(()=>draftEndsWith('坐标\r\nPabcYzy'),'Conflicting edits were not journaled');
    assert.equal(read(),'external\r\n');
    assert(!log.includes('panicked'));
    console.log('PASS queued save protects external changes and preserves unsaved work');
} finally {
    if (child.exitCode===null && !child.signalCode) {
        const exit=once(child,'exit');
        child.kill('SIGKILL');
        await exit;
    }
    console.log('Save checks',root);
}
