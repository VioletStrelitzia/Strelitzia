// Compare real editor pixels with the short-run and label caches off and on.
// Exercise both full cells and cells clipped against the scrolled viewport.
import assert from 'node:assert/strict';
import {spawn,execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {Fixtures} from '../benchmarks/fixtures.mjs';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root=fs.mkdtempSync(path.resolve('target/qa/glyphs-'));
const binary=path.resolve(process.env.VIOLET_BINARY||'target/release/violet');
const reference=path.resolve(process.env.VIOLET_COMPARE||binary);
const scale=Number(process.env.GPUI_X11_SCALE_FACTOR||1);
assert(Number.isFinite(scale) && scale>0);
const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8',timeout:5000}).trim();
const rows=Array.from({length:80},(_,i)=>
    `| **测点 ${i}** | 北岸 | ${i%4===0?'[链接](target.txt)':i%4===1?'~~过期~~':i%4===2?'♣ 🦀':'normal'} | ${i}.5 ℃ |`);
const table=['测量记录','','| 编号 | 地点 | 备注 | 温度 |','| --- | --- | :---: | ---: |',...rows].join('\n');
const mixed='office ffi fi\tCafe\u0301 汉字 $P(x,y)$ 𝛔 $\\sigma$ **测量** _office_ 𠀀 🙂 '
    +'עברית 42 السلام عليكم ٣٤٥ 123';
const source='    - **目的**：'+('使用高斯滤波减少噪声。参数 $\\sigma$ 控制平滑程度。').repeat(16);
const note=[mixed,'',source,'',mixed,'',mixed].join('\r\n');
const links=['- [ ] 记录 $P(x,y)$ 和 $\\sigma$ 参数','- [x] [[北岸#温度|站点 A]] 的区间',
    '    - 1. 采集范围与 **结果**','', '查看 [[Delta|Δ 变化]] 与 [记录](a.md)。',
    '', '| 序号 | 任务 | 公式 |','|---:|---|---|','| 1 | **检查** [[目标]] | $P(x,y)$ |',
    '',mixed,'','🧭 霁 江湖 汉字 e\u0301'].join('\r\n');
const settings=path.join(root,'violet');
fs.mkdirSync(settings);
const compareOffsets=process.env.VIOLET_OFFSET_AB==='1';
if (compareOffsets) assert.equal(binary,reference,'Use one image for the glyph preparation control');
const results=[];
const generated=new Fixtures(root);
console.log('Paint comparison',root);

async function capture(name,text,enabled) {
    const file=path.join(root,name);
    fs.writeFileSync(file,text);
    const env={...process.env,XDG_CONFIG_HOME:root,XDG_RUNTIME_DIR:root,
        XDG_STATE_HOME:fs.mkdtempSync(path.join(root,'state-')),VIOLET_TRACE:'1',
        VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',
        VIOLET_WORD_CACHE:enabled?'1':'0',VIOLET_CELL_REPLAY:enabled?'1':'0',VIOLET_LAZY_CJK:enabled?'1':'0'};
    if (compareOffsets) Object.assign(env,{
        VIOLET_WORD_CACHE:'1',VIOLET_CELL_REPLAY:'1',VIOLET_LAZY_CJK:'1',
        VIOLET_GLYPH_OFFSETS:enabled?'1':'0',VIOLET_GLYPH_TRACE:'1',
    });
    delete env.WAYLAND_DISPLAY;
    const app=spawn(enabled?binary:reference,[file],{cwd:root,env});
    let logs='';
    for(const stream of [app.stdout,app.stderr])stream.on('data',chunk=>logs+=chunk);
    try {
        for(let i=0;i<120 && !logs.includes('editor ready') && app.exitCode===null;i++)await wait(50);
        assert(logs.includes('editor ready'),logs.slice(-800));
        const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        const key=async k=>{x('key','--clearmodifiers',k);await wait(180)};
        const shots=[];
        const top=Math.ceil(113*scale);
        const height=Math.min(625,780-top-Math.ceil(28*scale));
        const contentWidth=920-Math.ceil(10*scale);
        assert(height>0 && contentWidth>0);
        const shot=async tag=>{
            await wait(220);
            const file=path.join(root,`${name}-${tag}-${Number(enabled)}.png`);
            execFileSync('import',['-window',id,'-crop',`920x${height}+0+${top}`,'-strip',file]);
            generated.capture(file);
            const rgb=execFileSync('convert',[file,'-depth','8','rgb:-'],{maxBuffer:4<<20});
            assert.equal(rgb.length,920*height*3);
            const digest=createHash('sha256').update(rgb).digest('hex');
            // The scroll thumb refines its length as more real row heights
            // become known. Include it in cache parity, omit it only from
            // the forward / reverse text-position comparison.
            const body=createHash('sha256');
            for(let y=0;y<height;y++)body.update(rgb.subarray(y*920*3,(y*920+contentWidth)*3));
            shots.push([tag,digest,body.digest('hex')]);
        };
        x('windowfocus',id,'windowsize',id,'920','780');
        await key('ctrl+b');
        x('mousemove','--window',id,'451','355');
        await wait(600);
        await shot('live');
        if(name==='table.md') {
            for(const [index,direction] of ['5','5','5','4','4','4'].entries()){
                x('click',direction);
                await shot('wheel'+index);
            }
            for(let i=0;i<3;i++)assert.equal(shots[i][2],shots.at(-1-i)[2],'reverse scroll moved text');
            assert(new Set(shots.map(s=>s[1])).size>=4);
        } else {
            await key('ctrl+shift+e');await shot('reading');
            await key('ctrl+shift+e');await key('ctrl+e');
            await key('ctrl+Home');await key('Down');await key('Down');await key('End');
            await shot('source');await key('shift+Up');await shot('selection');
            await key('Right');await key('x');await shot('input');await key('ctrl+z');
            assert(new Set(shots.map(s=>s[1])).size>=4);
        }
        if (compareOffsets && name==='mixed.md') {
            await key('ctrl+Home');await key('Down');await key('Down');await key('Home');
            x('key','--repeat','8','--delay','40','Right');
            await wait(600);
            for (const ch of 'violt') {
                await key(ch);
                await shot('shifted-'+ch);
            }
            const hits=logs.match(/violet-glyph hit/g)?.length||0;
            const batches=[...logs.matchAll(/violet-glyph ready=(\d+) bytes=(\d+) us=(\d+)/g)];
            assert(batches.every(m=>Number(m[1])<=96 && Number(m[2])<=128*1024));
            assert(enabled?hits>0:hits===0,'Unexpected use of prepared variants');
            console.log('Prepared mask hits',scale,Number(enabled),hits,'batches',batches.length);
        }
        assert(!logs.includes('panicked'));
        assert.equal(fs.readFileSync(file,'utf8'),text);
        return shots;
    }finally{
        if(app.exitCode===null){const end=once(app,'exit');app.kill();await end;}
    }
}
for(const [name,text] of [['table.md',table],['mixed.md',note],['links.md',links]]) {
    fs.writeFileSync(path.join(settings,'settings.toml'),name==='links.md'
        ?'theme="light"\nwidth="full"\n'
        :name==='table.md'
        ?'theme="light"\nwidth="full"\n'
        :'theme="dark"\nwidth="full"\n[fonts]\nserif="Violet Sans SC"\n');
    const before=await capture(name,text,false);
    const after=await capture(name,text,true);
    assert.deepEqual(after,before,`Pixel difference: ${name}`);
    results.push({name,frames:after});
    console.log(name,after.length,'matching RGB captures');
}
fs.writeFileSync(path.join(root,'results.json'),JSON.stringify(results,null,2)+'\n');
console.log('Released comparison captures', generated.finish());
