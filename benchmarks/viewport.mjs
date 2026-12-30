// VIOLET_GL=1 VIOLET_VIEWPORT=1 [VIOLET_TYPING=links|plain|table] sh tools/wayland
// VIOLET_VIEWPORT=math scrolls within one long paragraph of inline objects.
// XTest targets only nested Weston.
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';

export async function viewport(root, env, candidates) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    const typing = process.env.VIOLET_TYPING;
    if (typing) assert(['links','table','plain'].includes(typing),'Invalid typing workload');
    const math = process.env.VIOLET_VIEWPORT==='math';
    const stateMode = process.env.VIOLET_SCROLL_STATE;
    assert(!stateMode || (!math && !typing), 'State diagnostics require a scrolling table');
    const ScrollState = stateMode ? (await import('./scroll-state.mjs')).ScrollState : null;
    assert(!math || !typing,'Use separate scroll and typing runs');
    const filename = math ? 'coordinates.md' : 'table.md';
    const shared = path.join(root, filename);
    const data = math ? '坐标序列\n\n'+Array.from({length:800},(_,i)=>'点'+(i+1)+' $P(x,y)$ ').join('')+'\n\n末行' :
        typing === 'links' ? 'Plain text.\n\n' + Array.from({length:100}, (_,i) =>
        `[中文${i}](https://example.org/${'long/'.repeat(8)}) **重点** *text* \`code\` `.repeat(3)).join('\n') :
        typing === 'plain' ? 'Plain text.\n\n' + ('中文正文 plain text '.repeat(3)+'\n').repeat(100) :
        'Plain text.\n\n| Name | 任务 | 说明 |\n| --- | --- | --- |\n' +
        Array.from({length: 10000}, (_, i) => `| **R${i}** | 文件 | Test sample ${i} and more text. |\n`).join('');
    if (!stateMode) fs.writeFileSync(shared, data);
    const x = (...args) => execFileSync('xdotool', args, {encoding:'utf8'}).trim();
    const results = [];
    for (const [build, binary] of candidates) {
        const state = ScrollState ? new ScrollState(root, stateMode) : null;
        const file = state ? path.join(state.workspace, filename) : shared;
        if (state) fs.writeFileSync(file, data, {flag:'wx'});
        const app = spawn(binary, [file], {env:{...env, GPUI_MEASUREMENTS:'1', XDG_STATE_HOME:state?.state ?? path.join(root,build)}});
        if (state) for (const stream of [app.stdout, app.stderr]) state.observe(stream);
        let log = '';
        for (const stream of [app.stdout, app.stderr]) stream.on('data', chunk => log += chunk);
        const frames = () => [...log.matchAll(/viewport shaped=(\d+) grids=(\d+) paint_us=(\d+)/g)].map(m => m.slice(1).map(Number));
        const durations = () => [...log.matchAll(/frame duration: ([\d.]+)(ns|µs|ms|s)\s/g)]
            .map(([,value,unit]) => +value * ({ns:0.001,'µs':1,ms:1000,s:1e6})[unit]);
        try {
            await wait(1600);
            const id = x('search', '--onlyvisible', '--name', '.*').split('\n').find(id =>
                x('getwindowgeometry',id).includes('1440x960'));
            assert(id,'Nested Weston window missing');
            x('windowfocus',id,'mousemove','--window',id,'680','455');
            await wait(150);
            const adapter = log.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
            assert(adapter && frames().length,log.slice(-1200));
            const pss = () => Number(fs.readFileSync('/proc/'+app.pid+'/smaps_rollup','utf8').match(/^Pss:\s+(\d+)/m)[1]);
            const result = {build,adapter,initial_pss_kib:pss()};
            const wheel = button => ['click','--repeat','22','--delay','36',button];
            const actions = math ? [['scroll',Array.from({length:4},()=>[...wheel('5'),...wheel('4')]).flat()]] :
                typing ? [ ['cursor',['key','--repeat','8','--delay','50','Right']],
                ['insert',['key','--repeat','64','--delay','34','x']],
                ['erase',['key','--repeat','64','--delay','34','BackSpace']] ] :
                [ ['cursor',['key','--repeat','6','--delay','80','Right']],
                ['edit',['key','x']], ['scroll',['click','--repeat','650','--delay','32','5']] ];
            for (const [name,args] of actions) {
                const start = frames().length;
                const firstFrame = durations().length;
                // Drain frame logs while scrolling, even when the pipe fills.
                if (name === 'scroll') state?.begin();
                const input = spawn('xdotool',args);
                const [code] = await once(input,'exit');
                assert.equal(code,0);
                await wait(500);
                const samples = result[name] = frames().slice(start);
                if (typing && name !== 'cursor') {
                    // Keep every draw in the input interval, including caret
                    // updates and the parser's repaint after the last edit.
                    const times = durations().slice(firstFrame);
                    assert(times.length, 'Missing draw timings during ' + name);
                    result[name + '_frame_us'] = times;
                }
                if(name==='scroll') {
                    result.frame_us = durations().slice(firstFrame);
                    if (state) result.state_diagnostic=state.finish(samples, result.frame_us);
                    const frame = [...result.frame_us].sort((a,b)=>a-b);
                    assert(frame.length>=100,`Too few frame timings: ${frame.length}`);
                    console.log(build,'GPUI draw + present (us)',frame.length,frame[frame.length>>1],frame[Math.ceil(frame.length*.99)-1]);
                }
                assert(samples.length, name);
                const times = samples.map(s=>s[2]).sort((a,b)=>a-b);
                console.log(build,adapter,name,samples.length,'median/us',times[times.length>>1],
                    'p99/us',times[Math.ceil(times.length*.99)-1], 'shapes/grids', samples.slice(0,6));
            }
            if (typing) {
                const all = [...result.insert, ...result.erase];
                const input = all.filter(([shaped])=>shaped>0).map(s=>s[2]).sort((a,b)=>a-b);
                assert.equal(input.length,128,'Not all edits produced a distinct input frame');
                console.log(build,typing,'frames',all.length,'total/us',all.reduce((sum,s)=>sum+s[2],0),
                    'input median/us',input[input.length>>1],'p99/us',input[Math.ceil(input.length*.99)-1]);
            }
            if (math) {
                assert.equal(fs.readFileSync(file,'utf8'),data);
                assert(result.scroll.length>=100,'Too few viewport callbacks during math scrolling');
                result.formulas=800;
            }
            result.final_pss_kib=pss();
            results.push(result);
        } finally {
            state?.close();
            if (app.exitCode === null) { const end=once(app,'exit'); app.kill(); await end; }
        }
        if (state && process.env.VIOLET_EPHEMERAL_FIXTURES==='1' && fs.readFileSync(file,'utf8')===data)
            fs.unlinkSync(file);
    }
    fs.writeFileSync(path.join(root,'viewport.json'),JSON.stringify(results));
    if(!stateMode && process.env.VIOLET_EPHEMERAL_FIXTURES==='1' && fs.readFileSync(shared,'utf8')===data)fs.unlinkSync(shared);
    console.log('Viewport',root);
}
