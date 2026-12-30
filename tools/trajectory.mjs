// Exercise the ordinary native editor and verify bytes outside the selected
// field, including the original escapes and physical JSONL terminators.
import {check,x,key,copy,paste} from './interaction.mjs';
import fs from 'node:fs';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';
const sample=name=>fs.readFileSync('docs/traces/'+name,'utf8');
const ready=(ctx,n)=>ctx.until(()=>ctx.log().includes('trajectory viewport rows='+n));
async function revise(ctx,old,next) {
    const {file,shot,save}=ctx;
    const original=fs.readFileSync(file,'utf8');
    const replacement=original.replace(JSON.stringify(old),JSON.stringify(next));
    assert.notEqual(replacement,original);
    assert.equal(await copy(),old);
    await key('Return');await key('ctrl+a');await paste(next);
    await shot('editing');await key('Escape');
    assert.equal(await copy(),old);
    await key('Return');await key('ctrl+a');await paste(next);
    await key('ctrl+Return');await wait(180);
    assert.equal(fs.readFileSync(file,'utf8'),original);
    assert.equal(await copy(),next);
    await save(replacement);
    await key('ctrl+z');await save(original);
    await key('ctrl+shift+z');await save(replacement);
    await key('ctrl+z');await save(original);
}
const atif=sample('trajectory.json');
await check('trajectory.json',atif,async ctx=>{
    const {shot,id}=ctx;
    await ready(ctx,7);
    x('windowsize',id,'1216','790');
    await key('Home');await key('Down');await key('Down');
    assert.equal(await copy(),'{"path": "lake.csv", "rows": 6}');
    await key('Right');
    assert.match(await copy(),/^time,station/);
    await shot('tool');
    await key('Left');assert.match(await copy(),/^{"path"/);
    await key('Down');await key('Down');
    await shot('message');
    await revise(ctx,JSON.parse(atif).steps[2].message,'北岸上升 1.3 cm。\n\n湖心上升 0.8 cm。\n来源："lake.csv"');
    await key('ctrl+backslash');await wait(240);await shot('split');
    await key('ctrl+shift+backslash');
    await key('ctrl+shift+t');await shot('schemas');await key('Escape');
    await key('ctrl+k');await paste('read-01');await wait(240);await key('Return');
    assert.match(await copy(),/^{"path"/);
    await key('ctrl+k');await paste('#7');await wait(200);await key('Return');
    assert.match(await copy(),/0.5 cm/);
    x('mousemove','--window',id,'114','127','click','1');await wait(200);
    await key('Home');assert.match(await copy(),/^{"path"/);
    await key('End');assert.match(await copy(),/^time,station/);
    await shot('filter');
    x('mousemove','--window',id,'22','128','click','1');
    await wait(180);await key('Home');
    assert.match(await copy(),/^核对/);
    await key('ctrl+shift+bracketleft');await key('End');
    assert.equal(await copy(),'哪座站的变化更大？');
    await key('ctrl+shift+bracketleft');await key('End');
    assert.match(await copy(),/0.5 cm/);
},'theme="light"\n',true);
const rollout=sample('rollout.jsonl').trimEnd().replaceAll('\n','\r\n')+'\r\n';
await check('rollout.jsonl','\ufeff'+rollout,async ctx=>{
    await ready(ctx,5);await key('End');
    const old='07:00 到 09:00，北岸升温 0.7 °C。';
    await ctx.shot('messages');
    await revise(ctx,old,'第一行\n第二行\\path "test" 𠀀');
    await key('ctrl+Return');
    assert.equal(await copy(),JSON.stringify(old));
},'theme="dark"\n',true);
await check('messages.json','{"messages":[{"role":"user","content":"Hello"},{"role":"assistant","content":"Tea?","extra":"\\u0061"}]}\n',async ctx=>{
    await ready(ctx,2);await key('Down');
    await revise(ctx,'Tea?','Coffee.\nYes.');
    await key('ctrl+shift+t');await paste('ordinary JSON tree');await key('Return');await ctx.data();
    await key('ctrl+shift+t');await paste('OpenAI');await key('Return');await wait(400);
    await key('Home');assert.equal(await copy(),'Hello');
},'language="en"\n');
await check('claude.jsonl','{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Test"},{"type":"tool_use","id":"a1","name":"read","input":{"x":3}}]}}\n{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"a1","content":"three"}]}}\n',async ctx=>{
    await ready(ctx,3);await key('Down');await key('space');assert.equal(await copy(),'three');
    await key('Left');assert.equal(await copy(),'{"x":3}');
});
const settings='[formats]\naudit={template="jsonl",schema="bench"}\n'+
    '[trajectories.bench]\ntitle="Run log"\nrecords=["$"]\nrole=["actor"]\naliases={bot="assistant",owner="user"}\n'+
    '[[trajectories.bench.parts]]\npath="$"\nbody=["data.text"]\n';
await check('custom.audit','{"actor":"owner","data":{"text":"Hi"}}\n{"actor":"bot","data":{"text":"Hello"}}\n',async ctx=>{
    await ready(ctx,2);await key('End');await revise(ctx,'Hello','好的');
},settings);
await check('mixed.runlog',sample('mixed.runlog'),async ctx=>{
    await ready(ctx,9);await key('Home');await key('Down');
    assert.equal(await copy(),'{"file":"today.csv"}');
    await key('Right');assert.equal(await copy(),'rows=42');
    await key('Down');assert.equal(await copy(),'共有 42 条记录。');
    await key('End');await ctx.shot('mixed');
    await key('Up');assert.equal(await copy(),'unique=41');
    await key('Left');assert.equal(await copy(),'{"field":"sample_id"}');
    await key('Right');await revise(ctx,'unique=41','unique=42\nverified=true');
},sample('mixed.toml'),true);
await check('ordinary.json','{"role":"manager","content":"Booking","name":"person"}\n',async ctx=>{
    await wait(250);
    assert(!ctx.log().includes('trajectory viewport'));
    await key('ctrl+e');await ctx.data();
});
await check('escaped.jsonl','{"role":"user","content":"question"}\n{"role":"assistant","content":"\\u8bfb\\u53d6 #2"}\n',async ctx=>{
    await ready(ctx,2);
    await key('ctrl+k');await paste('读取');await wait(180);await key('Return');
    assert.equal(await copy(),'读取 #2');
    await key('Return');await key('ctrl+a');await paste('A');await key('Return');await paste('B');
    await key('ctrl+s');await wait(320);
    assert.equal(fs.readFileSync(ctx.file,'utf8'),'{"role":"user","content":"question"}\n{"role":"assistant","content":"A\\nB"}\n');
    await key('ctrl+z');await ctx.save('{"role":"user","content":"question"}\n{"role":"assistant","content":"\\u8bfb\\u53d6 #2"}\n');
    await key('Return');await paste('discarded');
    fs.writeFileSync(ctx.file,'{"role":"user","content":"external"}\n');
    await wait(1200);await key('ctrl+s');await wait(280);
    assert.equal(fs.readFileSync(ctx.file,'utf8'),'{"role":"user","content":"external"}\n');
    await key('Escape');
});
// An oversized result stays a preview. Copy and source selection must
// still address the exact complete field, even after returning to the list.
const longResult='第一行\n附件 data:image/png;base64,'+'a'.repeat(300000);
const longInput=[
    {role:'user',content:'展示附件信息'},
    {role:'assistant',content:'读取中'},
    {role:'tool',content:longResult},
].map(x=>JSON.stringify(x)).join('\n')+'\n';
await check('oversize.jsonl',longInput,async ctx=>{
    await ready(ctx,3); await key('End');
    await ctx.shot('preview');
    assert((await copy())===longResult,'Long copy was truncated');
    await key('ctrl+Return');
    assert((await copy())===JSON.stringify(longResult),'Incomplete source range');
    await key('ctrl+e'); await key('Home');
    assert.equal(await copy(),'展示附件信息');
    assert(fs.readFileSync(ctx.file,'utf8')===longInput);
});
await check('plain.jsonl','{"role":"admin","content":"user"}\n',async ctx=>{
    await wait(220);assert(!ctx.log().includes('trajectory viewport'));
    await key('ctrl+e');await ctx.data();
});
await check('malformed.jsonl','{"role":"user","content":"first"}\n{"role":',async ctx=>{
    await wait(340);assert(!ctx.log().includes('trajectory viewport'));
    await key('ctrl+e');await key('ctrl+a');
    await paste('{"role":"user","content":"fixed"}\n');
    await ctx.save('{"role":"user","content":"fixed"}\n');
    await key('ctrl+e');await ready(ctx,1);assert.equal(await copy(),'fixed');
});
if (process.env.VIOLET_DROP_TEST) {
    const name='运行 01.jsonl';
    await check('drop.txt','No document selected',async ctx=>{
        if(process.env.VIOLET_MOUSE_FIRST) {x('mousemove','--window',ctx.id,'432','262');await wait(120);}
        const file=path.join(path.dirname(ctx.file),name);
        const source=spawn('/usr/bin/python3',['-B','tools/drag-fixture.py',file],{
            env:{...process.env,GDK_BACKEND:'x11',HOME:path.dirname(file)},stdio:['ignore','pipe','inherit']});
        let log=''; source.stdout.on('data',data=>log+=data);
        try{
            await ctx.until(()=>log.includes('ready'));
            const launcher=x('search','--onlyvisible','--name','^VioletDropSource$').split('\n')[0];
            x('windowmove',ctx.id,'0','0','windowsize',ctx.id,'1120','880',
                'windowmove',launcher,'1180','240','windowraise',launcher);
            await wait(240);
            x('mousemove','--window',launcher,'62','65','mousedown','1');
            for(let col=1230;col>525;col-=23){x('mousemove',String(col),'305');await wait(24);}
            await wait(260);x('mouseup','1');await wait(480);
            assert(log.includes('offered'),log);
            await ready(ctx,5);await ctx.shot('dropped');
            x('windowfocus',ctx.id);
            await key('End');assert.match(await copy(),/0.7 °C/);
            assert.equal(fs.readFileSync(file,'utf8'),rollout);
            assert.equal(fs.readFileSync(ctx.file,'utf8'),'No document selected');
        } finally {
            x('mouseup','1');
            if(source.exitCode===null&&!source.signalCode){const end=once(source,'exit');source.kill();await end;}
        }
    },'',false,{[name]:rollout});
}

const group=['{"role":"user","content":"input"}\n','{"role":"assistant","content":"value"}\n'].join('');
const filters=group.repeat(6000)+'{"role":"assistant","content":"结果 #6001"}\n';
await check('filters.jsonl',filters,async ctx=>{
    await ready(ctx,12001);
    await key('ctrl+k');await paste('role:assistant error:no');
    await ctx.until(()=>ctx.log().includes('event results count=6001'));
    await key('ctrl+Return');await key('ctrl+End');await wait(350);
    assert.equal(await copy(),'结果 #6001');
    await ctx.shot('last');
    await key('ctrl+k');await paste('#1');
    await ctx.until(()=>ctx.log().includes('event results count=1\n'));
    await key('Return');await wait(280);
    assert.equal(await copy(),'input');
    assert.equal(fs.readFileSync(ctx.file,'utf8'),filters);
});
