import {check, x, key, copy, paste} from './interaction.mjs';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';
await check('sample.csv', '\ufeff城市,站点,里程,备注\r\n杭州,"西湖,北岸",11.3,"跨行\r\n记录"\r\n南京,玄武湖,8,\r\n苏州,金鸡湖,14.2,骑行\r\n',async({data,id,shot,checkEdit})=>{
    await data(); await shot('light');
    await key('Down'); await key('Right');
    assert.equal(await copy(),'西湖,北岸');
    await key('Return'); await paste('discard'); await key('Escape');
    assert.equal(await copy(),'西湖,北岸');
    await checkEdit('新,"站点"','"西湖,北岸"','"新,""站点"""');
    await key('ctrl+shift+e'); await key('Return'); await key('z'); await key('ctrl+shift+e');
    assert.equal(await copy(),'西湖,北岸');
    x('mousemove','--window',id,'100','155','click','--repeat','2','--delay','75','1');
    await wait(240);
    await checkEdit('合肥','杭州','合肥',null);
    await key('ctrl+backslash'); await shot('split');
    await key('ctrl+shift+backslash');
    await key('ctrl+e'); await key('ctrl+a');
    assert((await copy()).includes('西湖,北岸'));
},'theme = "light"\n');
for(const [ext,original,needle,replacement] of [
    ['json','{\n  "title": "测试",\n  "count": 23,\n  "rows": [true, null, {"a": "b"}]\n}\n','"测试"','"新值"'],
    ['toml','[server]\nname = "测试"  # preserved\nport = 5400\n','"测试"','"新值"'],
    ['yaml','server: 测试 # preserved\nports: [80, 8080]\n','测试','"新值"'],
    ['jsonl','{"name":"测试"}\n{"name":"乙"}\n','"测试"','"新值"']
]) await check('sample.'+ext,original,async ({data,shot,checkEdit,file})=>{
    await key('ctrl+e'); await data();
    await key('Left'); await key('Right'); await key('Down');
    await shot('tree');
    assert.equal(await copy(),needle);
    await key('Return'); await paste('['); await key('Return');
    assert.equal(fs.readFileSync(file,'utf8'),original);
    await shot('invalid'); await key('Escape');
    await checkEdit(replacement,needle,replacement);
    await key('ctrl+Return');
    assert.equal(await copy(),needle);
},'theme="dark"\n');
await check('sample.psv','one|two\n3|4\n',async({data,checkEdit})=>{
    await data(); await key('Tab'); assert.equal(await copy(),'two');
    await checkEdit('x|y','two','"x|y"');
},'language="en"\n[formats]\npsv={template="csv",delimiter="|",header=false}\n');
await check('broken.csv','a,"broken\n',async({shot,save,log})=>{
    await shot('error');
    assert(!log().includes('data viewport'));
    await key('ctrl+e');await key('ctrl+a');await paste('a,b');
    await save('a,b');
    await key('ctrl+e');
    assert(log().includes('data viewport'));
});
await check('scroll.tsv','group\titem\tvalue\n'+Array.from({length:65000},(_,n)=>[n,'中文数据',n+1].join('\t')+'\n').join(''),async({data,shot,id,log})=>{
    await data();
    await key('ctrl+End');
    assert.equal(await copy(),'65000');
    await shot('end');
    await key('ctrl+Home');
    assert.equal(await copy(),'group');
    x('mousemove','--window',id,'320','395','click','--repeat','20','--delay','30','5');
    await wait(240);
    await shot('scroll');
    const frames=[...log().matchAll(/data viewport rows=65001 labels=(\d+) paint_us=(\d+)/g)];
    assert(frames.length>=10);
    assert(frames.every(m=>Number(m[1])<160),'offscreen rows were painted');
});
await check('wide.csv',Array.from({length:3},(_,i)=>Array.from({length:4096},(_,j)=>i+'-'+j).join(',')).join('\n'),async({data,shot,log,id})=>{
    await data(); await key('ctrl+End');
    assert.equal(await copy(),'2-4095');
    await shot('last');
    await key('shift+Tab'); assert.equal(await copy(),'2-4094');
    await key('ctrl+Home');
    x('mousemove','--window',id,'110','155','keydown','Shift_L','click','--repeat','8','--delay','45','5','keyup','Shift_L');
    await wait(300);x('click','1');await wait(250);
    const scrolled=await copy();
    assert(/^1-\d+$/.test(scrolled) && scrolled!=='1-0',scrolled);
    assert([...log().matchAll(/data viewport rows=3 labels=(\d+) paint_us=(\d+)/g)].every(m=>Number(m[1])<80));
});
await check('external.csv','a,b\nA,B\n',async({data,file,shot})=>{
    await data(); await key('Down'); await key('Return');
    await paste('stale');
    fs.writeFileSync(file,'a,b\nC,D\n');
    await wait(1200); await key('Return'); await key('ctrl+s'); await wait(450);
    assert.equal(fs.readFileSync(file,'utf8'),'a,b\nC,D\n');
    await shot('stale'); await key('Escape');
    assert.equal(await copy(),'C');
});
await check('linked.json','{"sensor":{"mode":"idle","count":12},"unit":"ms"}',async({data,shot,save,file})=>{
    await key('ctrl+backslash'); await data(); await key('Down'); await key('Left'); await key('Down');
    assert.equal(await copy(),'"ms"');
    await key('Up');await key('Right');await key('Right');
    assert.equal(await copy(),'"idle"');
    await key('Return'); await paste('"running"'); await key('Return');
    assert(!fs.readFileSync(file,'utf8').includes('running'));
    await key('ctrl+Return'); assert.equal(await copy(),'"running"');
    await paste('"paused"');
    await save('{"sensor":{"mode":"paused","count":12},"unit":"ms"}');
    await wait(250); await shot('both');
    await key('ctrl+shift+backslash'); assert.equal(await copy(),'"paused"');
    await key('ctrl+backslash'); await key('ctrl+End');
    await key('ctrl+shift+backslash'); assert.equal(await copy(),'"ms"');
},'language="en"\ntheme="dark"\n');
const link = destination=>'Title\n\n[Open target]('+destination+'.txt) · **live**\n';
await check('targets.md',link('first'),async({id,shot,log})=>{
    await key('ctrl+Tab'); await wait(300);
    await key('ctrl+Tab'); await wait(300);
    const offset=log().length;
    await key('ctrl+Tab'); await wait(300);
    await shot('revisit');
    const frames=[...log().slice(offset).matchAll(/viewport shaped=(\d+)/g)];
    assert(frames.length && frames.every(m=>+m[1]===0),'identical visible rows should reuse their shapes');
    await key('ctrl+a');
    const source=await copy();
    assert([link('first'),link('second')].includes(source));
    await key('ctrl+Home');
    x('mousemove','--window',id,'127','192','keydown','Control_L','click','1','keyup','Control_L');
    await wait(450);
    await key('ctrl+a');
    const destination=await copy();
    assert.equal(destination,source===link('first')?'First!':'Second!');
},'width="fluid"\n',false,{'other.md':link('second'),'first.txt':'First!','second.txt':'Second!'});
for (const [name, settings, keys, selected] of [
    ['observations.csv','theme="light"',['Down','Down','End'],'东南风, 水面平缓'],
    ['stations.json','theme="dark"',['ctrl+backslash','Down','Down','Down','Down','Down'],'"北岸"'],
    ['report.toml','theme="light"',['ctrl+e','Down','Down','Down'],'"observations.csv"'],
    ['pipeline.yaml','theme="dark"',['ctrl+e','Down','Down','Down','Down'],'observations.csv'],
]) {
    const source=fs.readFileSync(path.resolve('docs/data',name),'utf8');
    await check(name,source,async({data,id,shot})=>{
        x('windowsize',id,name.endsWith('json')?'1300':'1110',name.endsWith('csv')?'688':'850');
        for(const k of keys) await key(k);
        await data();
        await shot('example');
        assert.equal(await copy(),selected);
    },settings+'\n',true);
}
