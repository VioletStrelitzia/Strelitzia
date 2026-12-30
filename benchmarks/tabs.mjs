// Run under tools/smoke tabs. The first viewport event measures response, not GPU completion.
import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {memory} from './residency.mjs';
import {Fixtures} from './fixtures.mjs';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root = fs.mkdtempSync(path.resolve('target/qa/tabs-'));
const dir = path.join(root, 'notes');
const generated = new Fixtures(root);
// Twelve notes must exceed the inactive cache budget even with compact inline marks.
const paragraphs = process.env.VIOLET_SWEEP ? 36000 : 6000;
fs.mkdirSync(dir);
const note = i => `# Note ${i}\n\n` + '正文 **粗体** 和 [链接](example.md) 与 `code`。\n\n'.repeat(paragraphs);
const files = Array.from({length: 12}, (_, i) => {
    const p = path.join(dir, `note-${i}.md`);
    const contents = note(i);
    fs.writeFileSync(p, contents, {flag:'wx'});
    generated.input(p, contents);
    return p;
});
const env = {...process.env, XDG_STATE_HOME:root, XDG_CONFIG_HOME:root, XDG_RUNTIME_DIR:root,
    VIOLET_TRACE:'1', VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;
const builds = [['current',process.env.VIOLET_BINARY || 'target/release/violet']];
if (process.env.VIOLET_COMPARE) builds.unshift(['baseline', process.env.VIOLET_COMPARE]);
const images = Object.fromEntries(builds.map(([name,bin]) => [name,{
    bytes:fs.statSync(bin).size, sha256:createHash('sha256').update(fs.readFileSync(bin)).digest('hex'),
}]));
fs.writeFileSync(path.join(root,'images.json'),JSON.stringify(images,null,2));
const x = (...args) => execFileSync('xdotool',args,{encoding:'utf8'}).trim();
const tickHz = Number(execFileSync('getconf',['CLK_TCK']));
const results = [];
console.log('Tab measurements', root);
for (let round=0; round<Number(process.env.VIOLET_ROUNDS || 1); round++) {
    for (const [build,bin] of round%2 ? builds.toReversed() : builds) {
        const app = spawn(bin,files,{env});
        let logs='', start, switchMs;
        const read = data => {
            logs += data.toString().replace(/\x1b\[[\d;]*m/g,'');
            if (start && switchMs===undefined && logs.includes('viewport shaped=')) switchMs=performance.now()-start;
        };
        app.stdout.on('data',read);
        app.stderr.on('data',read);
        try {
            await wait(3500);
            assert.equal((logs.match(/buffer ready/g)||[]).length, files.length,logs.slice(-600));
            const proc = file => fs.readFileSync(`/proc/${app.pid}/${file}`,'utf8');
            const loaded = memory(app.pid);
            const row = {round,build,pssKiB:loaded.pss,anonKiB:loaded.anon,swapPssKiB:loaded.swap,
                peakRssKiB:Number(proc('status').match(/VmHWM:\s+(\d+)/)[1]),
                cpuMs:proc('stat').split(' ').slice(13,15).reduce((a,x)=>a+Number(x),0)*1000/tickHz};
            x('windowfocus',x('search','--onlyvisible','--name','Violet').split('\n')[0]);
            await wait(150);
            logs=''; start=performance.now();
            const input=spawn('xdotool',['key','ctrl+Tab']);
            await once(input,'exit');
            await wait(1000);
            assert(Number.isFinite(switchMs),logs.slice(-500));
            row.switchMs=Number(switchMs.toFixed(2));
            row.afterSwitchKiB=memory(app.pid).pss;
            if (process.env.VIOLET_SWEEP) {
                const cycle = async () => { x('key','ctrl+Tab'); await wait(450); };
                for (let i=1; i<files.length; i++) await cycle();
                const full=memory(app.pid);
                row.fullCycleKiB=full.pss;
                row.fullCycleAnonKiB=full.anon;
                row.fullCycleSwapPssKiB=full.swap;
                row.fullCyclePeakRssKiB=Number(proc('status').match(/VmHWM:\s+(\d+)/)[1]);
                row.evictions=(logs.match(/projection evicted/g)||[]).length;
                if (build==='current') assert(row.evictions>0,'expected pressure on the inactive cache');
                // Keep live edits while their projection is evicted, then undo them.
                x('key','ctrl+Home','x');await wait(420);logs='';
                for (let i=0; i<files.length; i++) await cycle();
                row.dirtyEvictions=(logs.match(/projection evicted.*dirty=true/g)||[]).length;
                if (build==='current') assert(row.dirtyEvictions>0,logs.slice(-800));
                x('key','ctrl+s');await wait(400);
                const modified=files.filter(p=>fs.readFileSync(p,'utf8').startsWith('x# Note'));
                assert.equal(modified.length,1,'dirty text lost during eviction');
                const original = note(files.indexOf(modified[0]));
                assert(fs.readFileSync(modified[0], 'utf8') === 'x' + original, 'save changed unrelated text');
                x('key','ctrl+z');await wait(200);x('key','ctrl+s');await wait(450);
                assert(fs.readFileSync(modified[0], 'utf8') === original, 'undo lost during eviction');
            }
            console.log(JSON.stringify(row));
            results.push(row);
        } finally {
            if (app.exitCode===null) { const done=once(app,'exit');app.kill();await done; }
        }
    }
}
fs.writeFileSync(path.join(root,'results.json'),JSON.stringify(results,null,2));
console.log('Released synthetic notes', generated.finish());
