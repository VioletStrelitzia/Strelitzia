// Count actual Git status subprocesses, not UI events. Use only a temporary repository.
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root=fs.mkdtempSync(path.resolve('target/qa/status-'));
const repo=path.join(root,'repo');
const dirs=Array.from({length:12},(_,i)=>path.join(repo,'dir'+i));
const nested=dirs.at(-1);
for(const dir of dirs)fs.mkdirSync(dir,{recursive:true});
for(const cwd of [repo,nested])execFileSync('git',['init','-q','-b','main'],{cwd});
for(const [name,bin] of [['baseline',process.env.VIOLET_COMPARE],['current',process.env.VIOLET_BINARY||'target/release/violet']]){
    if(!bin) continue;
    const trace=path.join(root,name+'.jsonl');
    const env={...process.env,HOME:root,XDG_STATE_HOME:root,XDG_CONFIG_HOME:root,XDG_RUNTIME_DIR:root,
        VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',GIT_TRACE2_EVENT:trace};
    delete env.WAYLAND_DISPLAY;
    const app=spawn(bin,dirs,{env,stdio:'ignore'});
    try {
        await wait(1800);
        assert.equal(app.exitCode,null);
        const events=fs.readFileSync(trace,'utf8').trim().split('\n').map(l=>JSON.parse(l));
        const count=events.filter(e=>e.event==='cmd_name' && e.name==='status').length;
        const roots=new Set(events.filter(e=>e.event==='def_repo').map(e=>e.worktree));
        console.log(name,'status',count,'repositories',roots.size);
        assert(roots.has(repo) && roots.has(nested));
        if(name==='current') assert.equal(count,2);
    } finally { if(app.exitCode===null){const end=once(app,'exit');app.kill();await end;} }
}
