// Extra cache-pressure controls for the synthetic soak script only.
// Timestamp Tab with the same XTest sender as the long-note benchmark.
import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';
import {promisify} from 'node:util';

const exec = promisify(execFile);
const sender = fileURLToPath(new URL('./type-keys.py', import.meta.url));

export function timing(events, sent) {
    const after = events.filter(t => t >= sent);
    assert(after.length, 'No document viewport after switching');
    return {
        first_us: Number(after[0] - sent) / 1000,
        last_observed_us: Number(after.at(-1) - sent) / 1000,
        callbacks: after.length,
    };
}

export function pressure(home, session, tabs) {
    assert(session?.WAYLAND_DISPLAY === 'violet-test' && !session.DISPLAY);
    assert(process.env.XAUTHORITY?.includes('xvfb-run') && !process.env.VIOLET_TAB_STAGES);
    assert.equal(tabs, 100, 'Select 100 mixed tabs only');
    const budget = Number(process.env.VIOLET_SOAK_CACHE_MIB);
    assert([32,128].includes(budget), 'Compare the default 32 MiB budget and 128 MiB');
    const settings = path.join(home, 'violet');
    fs.mkdirSync(settings);
    fs.writeFileSync(path.join(settings, 'settings.toml'), 'cache_mib = '+budget+'\n', {flag:'wx'});
    const samples = [];
    const events = [];
    let capture = false;
    const summary = {budget_mib:budget, multiplier:3, samples};
    return {
        summary,
        observe(line) {
            if (capture && line.includes('viewport shaped=')) events.push(process.hrtime.bigint());
        },
        async measure({focus, until, key, read, original}) {
            for (let i=0; i<tabs; i++) {
                events.length = 0;
                capture = true;
                const {stdout} = await exec('python3',['-B',sender,'--next-tab','30'],{timeout:5000});
                const sent = BigInt(stdout.trim());
                await wait(240);
                capture = false;
                samples.push(timing(events,sent));
            }
            // The Markdown document was dirtied before the first pass through
            // the tabs. Two full passes must preserve both the edit and undo.
            assert.equal(read(), original, 'Unrequested disk write during pressure');
            await focus();
            key('ctrl+s');
            await until(()=>read()==='\ufeffq'+original.slice(1),'Pending edit lost under pressure');
            key('ctrl+z','ctrl+s');
            await until(()=>read()===original,'Undo lost under pressure');
            summary.undo_verified = true;
        },
    };
}
