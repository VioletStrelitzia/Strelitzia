// One local project from a note through scoped changes to a safe link rename.
import {check,x,key,paste,copy} from './interaction.mjs';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {setTimeout as wait} from 'node:timers/promises';

const note = [
    '# 北岸水温观测',
    '',
    '12 月 28 日 · 北岸与湖心同步测量',
    '',
    '新探头的两组读数都在预期范围内。原始数据见 [[A-采样记录#读数|各时段读数]]，采样脚本见 [温度校正](measure.py)。',
    '',
    '## 上午记录',
    '',
    '| 时间 | 样本 | 位置 | 水温 | 与前次之差 |',
    '| --- | --- | --- | ---: | ---: |',
    '| 07:00 | sample8 | 北岸 | 8.1 °C | −0.2 °C |',
    '| 08:00 | sample9 | 湖心 | 8.3 °C | +0.1 °C |',
    '| 09:00 | sample10 | 北岸 | 8.8 °C | +0.7 °C |',
    '',
    '## 校对',
    '',
    '- [x] 复核两站的记录时间和探头编号',
    '- [ ] 对照 [读数表](A-采样记录.md#读数) 标记异常点',
    '- [ ] 在平面坐标 $P(x,y)$ 上绘出各站点的温差，报告标准差 $\\sigma$。',
    '',
    '本次沿用上一批的校准系数。把重复测量的平均值与初次读数比较后，再汇总到月报。'
].join('\n');
const record='# 采样记录\n\n## 读数\n\nsample8 与 sample9 使用同一套校准系数。\n';
const code='def adjusted(sample8, offset):\n    return sample8 + offset\n';
await check('B-观测笔记.md',note,async ctx=>{
    const {file,id,shot,until,log}=ctx;
    const folder=path.dirname(file);
    const original=path.join(folder,'A-采样记录.md'), renamed=path.join(folder,'A-分时读数.md');
    await key('ctrl+p');await paste('B-观测笔记');await wait(210);await key('Return');
    await wait(500);await key('ctrl+Home');
    await key('ctrl+shift+h');await paste('sample([0-9])');await key('alt+r');
    await key('alt+w');await key('Tab');await paste('trial$1');
    await key('alt+i');await paste('*.md');await wait(280);
    await until(()=>log().includes('workspace results hits=4 files=2 ready=true'));
    await key('Down');await key('alt+x');await wait(200);
    x('mousemove','--window',id,'1','1');
    await shot('review');
    assert.equal(fs.readFileSync(original,'utf8'),record);
    assert.equal(fs.readFileSync(file,'utf8'),note);
    await key('Escape');await wait(200);
    x('keydown','Control_L','mousemove','--window',id,'852','262','click','1','keyup','Control_L');
    await wait(530);await key('ctrl+a');
    assert.equal(await copy(),record);
    await key('alt+Left');await wait(520);
    x('mousemove','--window',id,'417','672','click','1');await wait(230);
    await saveTask();
    async function saveTask(){
        await ctx.save(note.replace('- [ ] 对照','- [x] 对照'));
        await key('ctrl+z');await ctx.save(note);
    }
    await key('ctrl+1');await wait(410);
    await shot('before');
    x('mousemove','--window',id,'95','121','click','3');await wait(220);
    x('mousemove','--window',id,'144','200','click','1');await wait(220);
    const mark=log().length;
    await paste('A-分时读数');await key('Return');
    await until(()=>fs.existsSync(renamed)&&log().slice(mark).includes('workspace results hits=2 files=1 ready=true'));
    assert(!fs.existsSync(original));
    await shot('rename');
    // Rename opens a read-only list of proposed changes without taking
    // focus from the editor. Use the explicit Apply control.
    x('mousemove','--window',id,'57','146','click','1');
    await until(()=>log().slice(mark).includes('workspace applied n=1 count=2'));
    assert.equal(fs.readFileSync(renamed,'utf8'),record);
    assert.equal(fs.readFileSync(file,'utf8'),note);
    await ctx.save(note.replaceAll('A-采样记录','A-分时读数'));
    assert.equal(fs.readFileSync(path.join(folder,'measure.py'),'utf8'),code);
    await key('ctrl+z');await ctx.save(note);
    await key('ctrl+alt+m');await shot('ledger');
},'theme="light"\n',true,{'A-采样记录.md':record,'measure.py':code});


// More tabs than can fit. Wheel-scroll without activating a file, select a
// visible tab, pin it, resize and verify the actual document behind the label.
const pages=Object.fromEntries(Array.from({length:23},(_,i)=>[
    'slot-'+String(i+1).padStart(2,'0')+'.md', 'page '+(i+1),
]));
await check('slot-00.md','page 0',async ctx=>{
    const {id,until,log,shot}=ctx;
    await until(()=>(log().match(/buffer ready/g)||[]).length===24);
    await key('ctrl+p');await paste('slot-00.md');await wait(250);await key('Return');
    const read=async()=>{await key('ctrl+a');return copy()};
    assert.equal(await read(),'page 0');
    await key('ctrl+shift+i'); // Move the current document to the first slot.
    await wait(230);await shot('pinned');
    const click=async button=>{x('mousemove','--window',id,'78','54','click',button);await wait(280)};
    await click('5');
    assert.equal(await read(),'page 0','scroll changed the active document');
    await click('1');
    const second=await read();
    assert.match(second,/^page [1-9]\d?$/);
    await key('ctrl+shift+i');await key('ctrl+w');await key('ctrl+shift+y');await wait(360);
    assert.equal(await read(),second);
    x('windowsize',id,'560','660');await wait(310);
    await key('ctrl+Tab');assert.notEqual(await read(),second);
    await key('ctrl+shift+Tab');assert.equal(await read(),second);
    await shot('narrow');
    for(const [name,value] of Object.entries(pages)){
        assert.equal(fs.readFileSync(path.join(path.dirname(ctx.file),name),'utf8'),value);
    }
},'theme="light"\n',true,pages);
