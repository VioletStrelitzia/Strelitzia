// Exercise only temporary files under a private X server with no system CJK fonts.
import assert from 'node:assert/strict';
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';

assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const root = fs.mkdtempSync(path.resolve('target/qa/fonts-'));
const dir = path.join(root, '中文工作区');
const file = path.join(dir, '中文排版.md');
const sample = '# 中文排版与阅读\n\n春风又绿江南岸，明月何时照我还？\n\n' +
    '**粗体中文**、繁體漢字、[超链接](notes.md) 与 `let 名称 = 文字;`。\n\n' +
    '| 类别 | 内容 |\n| --- | --- |\n| 文件 | 笔记、代码与图表 |\n| 测试 | 标点：你好，世界！ |\n\n' +
    '```mermaid\nflowchart LR\n  A[打开文件] --> B[编辑内容] --> C[保存修改]\n```\n';
fs.mkdirSync(dir);
fs.mkdirSync(path.join(root, 'violet'));
const env = {...process.env, FONTCONFIG_FILE:path.join(root, 'fonts.conf'), XDG_RUNTIME_DIR:root,
    XDG_CONFIG_HOME:root, XDG_STATE_HOME:root, VIOLET_TRACE:'1', VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json'};
delete env.WAYLAND_DISPLAY;
fs.writeFileSync(env.FONTCONFIG_FILE, `<fontconfig><dir>/usr/share/fonts/truetype/dejavu</dir><cachedir>${root}/cache</cachedir></fontconfig>`);
assert.equal(execFileSync('fc-list', [':lang=zh', 'family'], {env}).length, 0);
const x = (...args) => execFileSync('xdotool', args, {encoding:'utf8'}).trim();
const key = async k => { x('key', '--clearmodifiers', k); await wait(250); };
console.log('Font screenshots', root);
for (const lang of ['zh-CN', 'en']) {
    fs.writeFileSync(file, sample);
    fs.writeFileSync(path.join(root, 'violet/settings.toml'), 'theme="light"\n' + (lang === 'en' ? 'language="en"\n' : ''));
    const child = spawn(process.env.VIOLET_BINARY || 'target/release/violet', [dir, file], {env});
    let log = '';
    for (const s of [child.stderr, child.stdout]) s.on('data', b => log += b.toString().replace(/\x1b\[[\d;]*m/g,''));
    try {
        for (let i=0; i<70 && !/diagram rendered.*ok=true/.test(log); i++) await wait(100);
        assert.match(log, /diagram rendered.*ok=true/);
        const id = x('search', '--onlyvisible', '--name', '^(Violet|Strelitzia)$').split('\n')[0];
        x('windowfocus', id);
        const shot = async name => { await wait(220); execFileSync('import', ['-window',id,path.join(root, `${lang}-${name}.png`)]); };
        const click = async (a,b,button=1) => { x('mousemove','--window',id,String(a),String(b),'click',String(button)); await wait(260); };
    await shot('document');
    if (lang === 'zh-CN') {
      const config = path.join(root, 'violet/settings.toml');
      await click(1120,18);
      await shot('settings');
      await click(780,353);
      assert.match(fs.readFileSync(config, 'utf8'), /^language = "en"\n/);
      await shot('english');
      await key('Escape');
      await key('ctrl+comma');
      await key('Left');
      await key('Escape');
      assert.match(fs.readFileSync(config, 'utf8'), /^language = "zh-CN"\n/);
    }
        await key('ctrl+shift+p');
        await shot('palette');
        // Search using the language opposite to the visible labels, and execute Save.
        await key('Escape');
        await key('ctrl+End');
        await key('x');
        await key('ctrl+shift+p');
        execFileSync('xclip', ['-selection','clipboard','-i'], {input:lang === 'en' ? '保存' : 'save', stdio:['pipe','ignore','ignore']});
        await key('ctrl+v');
        await shot('filter');
        await key('Return');
        await wait(300);
        assert.equal(fs.readFileSync(file,'utf8'),sample+'x');
        if (lang === 'en') continue;
        await key('y');
        await key('ctrl+w');
        await shot('dialog');
        await click(760,144);
        assert.equal(fs.readFileSync(file,'utf8'),sample+'x');
        await key('ctrl+w');
        await click(916,144);
        await wait(300);
        assert.equal(fs.readFileSync(file,'utf8'),sample+'xy');
        await click(90,116,3);
        await shot('menu');
        // Reach the last item without depending on the number of menu rows.
        await key('Up');
        await key('Return');
        await shot('delete');
        assert(fs.existsSync(file));
        await click(916,144);
        await wait(300);
        assert(!fs.existsSync(file));
        // All three buttons dispatch the same command but must own separate clicks.
        for (const [a,b,letter] of [[706,466,'a'],[1234,55,'b'],[238,58,'c']]) {
            await click(a,b);
            await key(letter);
            // A workspace creates a named file before opening its buffer.
            await key('Return');
            const created = path.join(dir,letter);
            for(let i=0; i<40 && !fs.existsSync(created); i++) await wait(50);
            assert(fs.existsSync(created));
            await wait(200);
            await key(letter);
            await key('ctrl+s');
            assert.equal(fs.readFileSync(created,'utf8'),letter);
        }
        await shot('new');
        for (const letter of ['a','b','c']) {
            await key('ctrl+Tab');
            await key('ctrl+a');
            await key('ctrl+c');
            assert.equal(execFileSync('xclip', ['-selection','clipboard','-o'], {encoding:'utf8',timeout:2000}), letter);
        }
    } finally {
        if (child.exitCode === null && !child.signalCode) { const done = once(child,'exit'); child.kill(); await done; }
    }
}
console.log('PASS no system CJK, Mermaid, bilingual command search, cancel/save/delete, new document buttons');

// Optional visual parity with normal system fonts. Compare only the editor,
// since the workspace path, Git summary and process-specific state can differ.
if (process.env.VIOLET_COMPARE) {
    const inputs = [
        '# 字体与字重 · Mixed typography','',
        '正文中的 **粗体中文**、*italic text*、[文档链接](notes.md) 和 `--name`。',
        '','| 观测站 | 说明 | 温度 |','| --- | --- | ---: |',
        '| 北岸 | 风速稳定，**定期记录** | 21.5 °C |',
        '| 湖心 | `sensor_02` 与 calibration | 20.2 °C |',
        '','A second paragraph with **different weights**, emoji 🌊 and العربية.',
        '','速度、温度、湿度，繁體標點。'.repeat(7),'',
    ].join('\n');
    const images={};
    fs.writeFileSync(file,inputs);
    for(const [build,bin] of [['before',process.env.VIOLET_COMPARE],['after',process.env.VIOLET_BINARY||'target/release/violet']]) {
        const isolated=path.join(root,build);
        fs.mkdirSync(path.join(isolated,'violet'),{recursive:true});
        fs.writeFileSync(path.join(isolated,'violet/settings.toml'),'theme="dark"\n');
        const platform={...env,XDG_STATE_HOME:isolated,XDG_CONFIG_HOME:isolated};
        delete platform.FONTCONFIG_FILE;
        const child=spawn(bin,[dir,file],{env:platform});
        let log='';
        for (const s of [child.stderr,child.stdout])s.on('data',b=>log+=b);
        const results=images[build]={};
        try {
            for (let i=0;i<100 && !log.includes('editor ready');i++)await wait(80);
            assert(log.includes('editor ready'),log.slice(-600));
            const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
            x('windowfocus',id);
            const capture=async (tag,crop='1000x690+270+116')=>{
                await wait(500);
                const png=path.join(root,build+'-'+tag+'.png');
                execFileSync('import',['-window',id,'-crop',crop,png]);
                results[tag]=execFileSync('identify',['-format','%#',png],{encoding:'utf8'});
            };
            await capture('live');
            x('key','ctrl+Home','key','--repeat','8','--delay','32','Right',
              'key','--repeat','36','--delay','14','x');
            await capture('typing');
            x('key','--repeat','19','--delay','14','shift+Left');
            await capture('selected');
            await key('Right');
            x('key','--repeat','36','--delay','14','BackSpace');
            await key('ctrl+Home');
            await capture('erased');
            await key('ctrl+s');
            assert.equal(fs.readFileSync(file,'utf8'),inputs,'Delete did not restore the fixture');
            x('windowsize',id,'990','760');
            await capture('narrow','650x500+270+116');
            x('windowsize',id,'1300','900');
            await wait(220);
            await key('ctrl+shift+e'); await capture('reading');
            await key('ctrl+alt+t'); await capture('light');
            await key('ctrl+e');await key('ctrl+e'); await capture('source');
            await key('ctrl+e');await key('ctrl+backslash'); await capture('split');
        } finally {
            if (child.exitCode===null && !child.signalCode) {const done=once(child,'exit');child.kill();await done;}
        }
    }
    fs.writeFileSync(path.join(root,'screens.json'),JSON.stringify(images,null,2));
    assert.deepEqual(images.after,images.before);
    console.log('PASS identical system-font pixels during edits, selection, resize, live, reading, light, source and split modes');
}
