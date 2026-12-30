// First real Wayland presentation on the current compositor. No screenshots,
// keyboard injection, shell extensions or interaction with another window.
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import {setTimeout as wait} from 'node:timers/promises';
import path from 'node:path';
import fs from 'node:fs';
import assert from 'node:assert/strict';
import {memory} from './residency.mjs';
import {clockOffset,feedback} from './presentation.mjs';

assert(process.env.VIOLET_NATIVE_PROBE==='1'&&process.env.WAYLAND_DISPLAY,'Requires an opt-in Wayland desktop');
const root=fs.mkdtempSync(path.resolve('target/bench-'));
const directory=path.join(root,'Empty');
fs.mkdirSync(directory);
const binary=fs.realpathSync(process.env.VIOLET_BINARY||'dist/violet');
const env={...process.env,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,VIOLET_PRESENT:'1',VIOLET_TRACE:'1'};
delete env.DISPLAY;
delete env.XDG_ACTIVATION_TOKEN;
const events=process.env.VIOLET_FRAME_EVENTS==='1';
if(events)env.WAYLAND_DEBUG='client';
const n=Number(process.env.VIOLET_ROUNDS||3);
assert(Number.isInteger(n)&&n>0&&n<=50);
const report={sha256:createHash('sha256').update(fs.readFileSync(binary)).digest('hex'),samples:[]};
for(let round=0;round<=n;round++){
    const raw=clockOffset();
    const row={round};
    if(events)row.protocol=[];
    const start=process.hrtime.bigint();
    const proc=spawn(binary,[directory],{cwd:directory,env});
    let logs='';
    const markers={opened_ms:'window ready',paint_ms:'root entries painted',gpu_submit_ms:'violet-present submit',
        swapchain_ms:'violet-present swapchain',feedback_received_ms:'violet-present timestamp='};
    for(const stream of [proc.stderr,proc.stdout]){
        let pending='';
        stream.on('data',b=>{
            const ms=Number((Number(process.hrtime.bigint()-start)/1e6).toFixed(3));
            const lines=(pending+b.toString().replace(/\x1b\[[\d;]*m/g,'')).split('\n');
            pending=lines.pop();
            for(const line of lines){
                // Never persist a protocol dump: keep only frame operation
                // names, relative times and process-local object numbers.
                if(events){
                    const match=/\b(wl_display|wl_callback|wl_surface|xdg_surface|xdg_toplevel|wp_presentation|wp_presentation_feedback|wp_fractional_scale_v1)[@#](\d+)\.(ack_configure|commit|attach|frame|configure|sync|done|feedback|discarded|presented|preferred_scale)\(/.exec(line);
                    if(match&&row.protocol.length<600)row.protocol.push([ms,match[1]+'.'+match[3],Number(match[2])]);
                }
                if(/violet-present |Selected GPU adapter: /.test(line))logs+=line+'\n';
                for(const [field,marker] of Object.entries(markers)){
                    if(row[field]===undefined&&line.includes(marker))row[field]=ms;
                }
            }
        });
    }
    try{
        for(let i=0;i<100 && proc.exitCode===null && !row.paint_ms;i++)await wait(30);
        assert(row.paint_ms,'Window did not draw');
        await wait(600);
        Object.assign(row,memory(proc.pid),feedback(logs,start,raw));
        row.adapter=logs.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
        report.samples.push(row);
        console.log(round,row.paint_ms,row.presentation_ms??'no feedback',row.feedback_received_ms,row.pss);
    }finally{
        if(proc.exitCode===null&&!proc.signalCode){
            const stop=once(proc,'exit');proc.kill();await stop;
        }
    }
    await wait(160);
}
fs.writeFileSync(path.join(root,'native.json'),JSON.stringify(report)+'\n',{flag:'wx'});
console.log('Native observations',root);
