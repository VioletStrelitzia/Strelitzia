// Operate the editor, including actual copies and disk round trips.
import {check,x,key,copy,paste} from './interaction.mjs';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {setTimeout as wait} from 'node:timers/promises';

const md='- [x] 已读 $P(x,y)$';
await check('writing.md',md,async({save,shot})=>{
    await key('ctrl+End');await key('Return');await paste('下一项');
    await save(md+'\n- [ ] 下一项');
    await key('ctrl+Return');await save(md+'\n- [x] 下一项');
    await key('Tab');await save(md+'\n    - [x] 下一项');
    await key('shift+Tab');await save(md+'\n- [x] 下一项');
    await key('Return');await key('Return');await save(md+'\n- [x] 下一项\n');
    await shot('list');
});
const grid='| a | b |\r\n| --- | --- |\r\n| $x$ | 上海\\|广州 |';
await check('grid.md',grid,async({save})=>{
    await key('ctrl+Home');await key('Right');await key('ctrl+alt+Right');
    await save('| a |   | b |\r\n| --- | --- | --- |\r\n| $x$ |   | 上海\\|广州 |');
    await key('ctrl+z');await save(grid);
    await key('ctrl+End');await key('ctrl+alt+Down');await save(grid+'\r\n|   |   |');
    await key('ctrl+z');await save(grid);
});
const raw='{"a":1.00,"a":[true,"\\\\"]}\r\n';
await check('format.json',raw,async({save,file})=>{
    await key('ctrl+a');await key('ctrl+alt+i');await wait(400);
    assert.equal(fs.readFileSync(file,'utf8'),raw);
    await save('{\r\n  "a": 1.00,\r\n  "a": [\r\n    true,\r\n    "\\\\"\r\n  ]\r\n}\r\n');
    await key('ctrl+z');await save(raw);
});
await check('title.md','# Title\n\n[[missing]] and [[other#sub|label]]',async({until,log,shot})=>{
    await key('ctrl+p');await paste('title.md');await wait(260);await key('Return');
    await key('ctrl+shift+p');await paste('broken-links');await key('Return');
    await until(()=>log().includes('workspace results hits=1 files=1 ready=true'));
    await shot('broken');
    await key('ctrl+p');await paste('other.md');await wait(250);await key('Return');
    const start=log().length;
    await key('ctrl+shift+l');
    await until(()=>log().slice(start).includes('workspace results hits=1 files=1 ready=true'));
    await shot('backlinks');
},'',false,{'other.md':'# sub\n\n第二个文件。'});
await check('caller.py','calculate(1)\n',async({until,log,shot})=>{
    await key('ctrl+Home');await key('Right');await key('ctrl+t');await paste('calculate');
    await until(()=>log().includes('workspace results hits=1 files=1 ready=true'));
    await shot('symbol');await key('Return');await wait(350);
    assert.equal(await copy(),'calculate');
    const n=log().length;await key('shift+96'); // The Xvfb keysym F12 also maps to Alt+F12.
    await until(()=>log().slice(n).includes('workspace results hits=2 files=2 ready=true'));
},'',false,{'math_ops.py':'def calculate(x):\n    return x + 1\n'});
await check('history.txt','working\n',async({file,shot,log})=>{
    const cwd=path.dirname(file);
    const git=(...args)=>execFileSync('git',['-c','user.name=Fixture','-c','user.email=test@example.invalid','-c','commit.gpgsign=false','-c','core.hooksPath=off',...args],{cwd,timeout:4000});
    git('init','-q');fs.writeFileSync(file,'initial\n');git('add','history.txt');git('commit','-qm','base');
    fs.writeFileSync(file,'staged\n');git('add','history.txt');fs.writeFileSync(file,'working\n');
    await wait(700);await key('ctrl+alt+d');await wait(390);await key('ctrl+a');
    assert.match(await copy(),/-staged\n\+working/);assert(log().includes('working tree gutter'));await shot('worktree');
    await key('ctrl+alt+shift+d');await wait(420);await key('ctrl+a');
    assert.match(await copy(),/-initial\n\+staged/);
    await key('ctrl+Home');for(let i=0;i<5;i++)await key('Down');await key('Return');await key('ctrl+a');
    assert.equal(await copy(),'working\n');
    assert.equal(fs.readFileSync(file,'utf8'),'working\n');
});
const pdf=fs.mkdtempSync(path.resolve('target/qa/paper-'));
fs.writeFileSync(path.join(pdf,'paper.tex'),String.raw`\documentclass{article}
\usepackage{hyperref}
\begin{document}
\section{Introduction}
Violet notes: P(x,y). One two three.
\newpage
\section{Experiment}
Results of second page. Five examples.
\end{document}
`);
for(let i=0;i<2;i++)execFileSync('pdflatex',['-no-shell-escape','-interaction=batchmode','-halt-on-error','paper.tex'],{cwd:pdf,timeout:12000});
await check('paper.pdf',fs.readFileSync(path.join(pdf,'paper.pdf')),async({log,until,shot})=>{
    await wait(800);
    await key('ctrl+shift+b');
    await until(()=>log().includes('PDF results count=2 contents=true'));
    await shot('outline');await key('Down');await key('Return');await wait(380);
    await key('ctrl+f');await paste('Five examples');
    await until(()=>log().includes('PDF results count=1 contents=false'));
    await key('Return');
    await until(()=>log().includes('PDF text layer page=2'));
    await wait(250);await shot('match');
    assert.equal(await copy(),'Five examples.');
});

await check('language.py','🪶 run(1)\n',async({until,log,file,shot})=>{
    await key('ctrl+End');await paste('unsaved');
    await key('ctrl+Home');await key('Right');await key('Right');
    await key('ctrl+shift+p');await paste('language-definition');await key('Return');
    await until(()=>log().includes('workspace results hits=1 files=1 ready=true'));
    await shot('server');
    x('mousemove','--window',x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0],'120','209','click','1');
    await wait(450);
    assert.equal(await copy(),'run');
    assert.equal(fs.readFileSync(file,'utf8'),'🪶 run(1)\n');
},'[language_servers.py]\nexecutable='+JSON.stringify(process.execPath)+'\nargs=['+JSON.stringify(path.resolve('tools/definition-fixture.mjs'))+']\n',false,{'名 target.py':'def run(x):\n    return x\n'});
const trace='{"role":"user","content":"question","timestamp":"2026-02-01T12:00:00Z"}\n'+
    '{"role":"assistant","content":"red secret","timestamp":"2026-02-01T12:01:01Z","usage":{"input_tokens":42,"output_tokens":9}}\n';
await check('analysis.jsonl',trace,async({log,until,file,shot})=>{
    await until(()=>log().includes('trajectory viewport rows=2'));
    await key('ctrl+k');await paste('role:assistant turn:1 error:no');await wait(300);await key('ctrl+Return');
    assert.equal(await copy(),'red secret');await shot('filtered');
    await key('ctrl+alt+k');await until(()=>log().includes('trace analysis ready redacted=false'));
    await key('ctrl+a');const report=await copy();
    assert(report.includes('61000 ms') && report.includes('42') && !report.includes('secret'));
    await key('ctrl+Tab');await key('ctrl+shift+p');await paste('trace-redact');await key('Return');
    await until(()=>log().includes('trace analysis ready redacted=true'));
    await key('ctrl+a');const exported=await copy();
    assert(!exported.includes('question')&&!exported.includes('secret')&&!exported.includes('timestamp'));
    assert.equal(exported.trim().split('\n').map(s=>JSON.parse(s)).length,2);
    assert.equal(fs.readFileSync(file,'utf8'),trace);
});
await check('diff-a.jsonl',trace,async({until,log,shot})=>{
    await until(()=>log().includes('trajectory viewport rows=2'));
    await key('ctrl+p');await paste('diff-b.jsonl');await wait(250);await key('Return');await wait(450);
    await key('ctrl+shift+k');await wait(350);await shot('diff');await key('Return');await wait(380);
    assert.equal(await copy(),'blue secret');
    await key('ctrl+backslash');
    assert.equal(await copy(),'red secret');await shot('paired');
},'',false,{'diff-b.jsonl':trace.replace('red secret','blue secret')});
