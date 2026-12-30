import { execFileSync, spawn } from 'node:child_process';
import {once} from 'node:events';
import { setTimeout as wait } from 'node:timers/promises';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
if(!process.env.XAUTHORITY?.includes('xvfb-run'))throw Error('Requires isolated display');
const root=fs.mkdtempSync(path.resolve('target/qa/ime-'));
const env={...process.env,HOME:root,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,XDG_RUNTIME_DIR:root,XDG_DATA_HOME:root,XDG_CACHE_HOME:root,XMODIFIERS:'@im=fcitx',VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',VIOLET_TRACE:'1',XDG_SESSION_TYPE:'x11',LC_ALL:'zh_CN.UTF-8',LANG:'zh_CN.UTF-8'};
delete env.WAYLAND_DISPLAY;
fs.mkdirSync(path.join(root,'fcitx5/conf'),{recursive:true});
fs.writeFileSync(path.join(root,'fcitx5/conf/xim.conf'),'UseOnTheSpot=True\n');
fs.writeFileSync(path.join(root,'fcitx5/config'),'[Behavior]\nPreeditEnabledByDefault=True\n');
fs.writeFileSync(path.join(root,'fcitx5/conf/pinyin.conf'),'PreeditMode="Composing pinyin"\nPreeditCursorPositionAtBeginning=False\n');
fs.writeFileSync(path.join(root,'fcitx5/profile'),'[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=pinyin\n\n[Groups/0/Items/0]\nName=keyboard-us\nLayout=\n\n[Groups/0/Items/1]\nName=pinyin\nLayout=\n\n[GroupOrder]\n0=Default\n');
const file=path.join(root,'input.md');
const prefix='开头 [中文链接](https://example.org/'+ 'abcdef/'.repeat(17)+') 后面的文字。'+'继续写一段中文。'.repeat(9);
fs.writeFileSync(file,prefix);
const ime=spawn('fcitx5',['--disable=cloudpinyin,wayland,waylandim,notificationitem','--enable=xim,pinyin'],{env,stdio:['ignore','ignore','pipe']});
ime.stderr.on('data',s=>console.log(s.toString().split('\n').filter(l=>/xim|pinyin|error|xcb/i.test(l)).join('\n')));
let app;
function run(cmd,...args){return execFileSync(cmd,args,{env,encoding:'utf8',timeout:3000}).trim()}
const x=(...args)=>run('xdotool',...args);
// The XIM context belongs to the focused window. A successful remote command
// can precede the new context when the Markdown process is replaced by CSV.
// Observe activation before sending any text. Never retry the edit itself.
async function activatePinyin(id) {
    assert.equal(x('getwindowfocus'),id);
    for (let attempt=0;attempt<4;attempt++) {
        run('fcitx5-remote','-o');
        run('fcitx5-remote','-s','pinyin');
        for (let i=0;i<8;i++) {
            await wait(60);
            if (run('fcitx5-remote')==='2' && run('fcitx5-remote','-n')==='pinyin') {
                assert.equal(x('getwindowfocus'),id);
                console.log('Active IM pinyin, window',id,'attempt',attempt+1);
                return;
            }
        }
        if (!run('fcitx5-remote','-n')) x('key','ctrl+space');
    }
    assert.fail('Pinyin did not activate in the focused test window');
}
try{
    await wait(1100);
    app=spawn(process.env.VIOLET_BINARY||'target/release/violet',[file],{env,stdio:['ignore','pipe','inherit']});
    let log='';
    app.stdout.on('data',s=>log+=s);
    await wait(1600);
    const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];x('windowfocus',id);x('key','ctrl+End');await wait(350);
    const capture=name=>{
        const png=path.join(root,name+'.png');
        run('import','-window',id,png);
        return run('convert',png,'-crop','300x38+315+131','-format','%#','info:');
    };
    console.log('Images',root);
    const initial=capture('initial');
    // Watch the unchanged first line throughout edits, including the parse delay.
    const recorder=spawn('ffmpeg',['-v','error','-f','x11grab','-framerate','100','-window_id',id,
        '-i',env.DISPLAY,'-vf','crop=300:38:315:131','-t','1.6','-f','framemd5','-'],{env,stdio:['ignore','pipe','inherit']});
    let output='';
    recorder.stdout.on('data',s=>output+=s);
    const end=once(recorder,'close');
    await wait(450);
    x('key','--repeat','10','--delay','45','space');
    x('key','--repeat','10','--delay','45','BackSpace');
    assert.equal((await end)[0],0);
    const frames=output.split('\n').filter(l=>l.startsWith('0,')).map(l=>l.split(',').at(-1));
    assert(frames.length>=100);
    console.log('Changed link frames:',frames.filter(v=>v!==frames[0]).length,'of',frames.length);
    await activatePinyin(id);
    x('type','--delay','90','nihao');await wait(350);
    const composing=capture('composing');
    const events=log.replace(/\x1b\[[\d;]*m/g,'').split('\n').filter(l=>l.includes('viewport shaped='));
    const preedit=events.filter(l=>l.includes('composing=true'));
    console.log('Inline preedit frames:',preedit.length,'/',events.length);
    assert(preedit.length>0,'Fcitx5 did not send inline preedit to Violet');
    console.log('Preedit paint times (us):',preedit.map(l=>Number(l.match(/paint_us=(\d+)/)[1])).join(','));
    x('key','Escape');await wait(250);
    assert.equal(capture('cancelled'),initial);
    // After cancelling a replacement, the next commit must replace the same selection.
    x('key','--repeat','3','shift+Left');await wait(150);
    x('type','--delay','60','pin');await wait(200);
    x('key','Escape');await wait(250);
    x('type','--delay','60','nihao');await wait(200);
    x('key','space');await wait(350);x('key','ctrl+s');await wait(500);
    assert.equal(fs.readFileSync(file,'utf8'),prefix.slice(0,-3)+'你好');
    x('key','ctrl+z');await wait(250);x('key','ctrl+End');await wait(150);
    x('type','--delay','60','nihao');await wait(200);
    x('key','space');await wait(500);
    run('fcitx5-remote','-c');await wait(300);x('key','ctrl+s');await wait(600);
    assert.equal(fs.readFileSync(file,'utf8'),prefix+'你好');
    const committed=capture('committed');
    x('key','ctrl+z');await wait(300);x('key','ctrl+s');await wait(600);assert.equal(fs.readFileSync(file,'utf8'),prefix);
    assert.equal(committed,initial,'Commit changed the link');
    assert.equal(composing,initial,'IME exposed the link while composing');
    assert.equal(new Set(frames).size,1,'Link flashed during typing');
    // A shorter external file would invalidate the outstanding replacement range.
    await activatePinyin(id);
    x('type','--delay','60','ni');await wait(250);
    fs.writeFileSync(file,'external\n');await wait(800);
    x('type','--delay','60','hao');await wait(200);x('key','space');await wait(350);
    assert.equal(capture('external'),initial,'External refresh replaced the composing buffer');
    x('key','ctrl+s');await wait(500);
    assert.equal(fs.readFileSync(file,'utf8'),'external\n');
    assert.equal(app.exitCode,null);
    console.log('PASS Fcitx5 Pinyin composition, cancellation, undo and external write');
    const done=once(app,'exit');app.kill();await done;
    if (process.env.VIOLET_MIXED_IME === '1') {
        const mixed=path.join(root,'mixed');
        fs.mkdirSync(mixed);
        const source=path.join(mixed,'anchor.md');
        const sibling=path.join(mixed,'scratch.py');
        const original='\ufeff# 标题\r\n\r\n测试 🪶\r\n';
        fs.writeFileSync(source,original);
        fs.writeFileSync(sibling,'def task():\n    return "文档"\n');
        // About 42 MiB. A regex that matches the tail of every file forces
        // a real cancellable scan, even with the kernel page cache warm.
        const documents=path.join(mixed,'corpus');fs.mkdirSync(documents);
        const text='The quick brown fox - 0123456789.\n'.repeat(20000);
        for(let n=0;n<64;n++)fs.writeFileSync(path.join(documents,n+'.txt'),text+'vltprobe'+n+'\n');
        app=spawn(process.env.VIOLET_BINARY||'target/release/violet',[mixed,source,sibling],{env,stdio:['ignore','pipe','pipe']});
        let report='';
        for(const s of [app.stdout,app.stderr])s.on('data',b=>report+=b.toString().replace(/\x1b\[[\d;]*m/g,''));
        const check=async(test,name)=>{
            for(let i=0;i<260&&app.exitCode===null;i++){
                if(test()) return;
                await wait(25);
            }
            console.log('Mixed diagnostics',report.match(/workspace results[^\n]*/g),fs.readFileSync(source,'utf8').slice(-48));
            assert.fail(name+'\n'+report.slice(-880));
        };
        await check(()=>(report.match(/buffer ready/g)||[]).length===2,'mixed open');
        await wait(400);
        const mid=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        x('windowfocus','--sync',mid);run('fcitx5-remote','-c');await wait(180);
        x('key','ctrl+p');await wait(135);x('type','anchor.md');await wait(350);
        x('key','Return');await wait(230);
        let overlap=0;
        const times=[];
        for(let n=0;n<5;n++){
            // Fcitx reserves Ctrl+Shift+F while pinyin is active. Focus
            // the sidebar before enabling IME so the key reaches Violet.
            run('fcitx5-remote','-c');await wait(125);
            x('key','--clearmodifiers','ctrl+shift+f');await wait(110);
            x('key','--clearmodifiers','ctrl+a',...(n===0?['alt+r']:[]));await wait(55);
            await activatePinyin(mid);
            execFileSync('xclip',['-selection','clipboard','-i'],
                {env,input:'vltprobe[0-9]+',stdio:['pipe','ignore','ignore'],timeout:2000});
            const start=report.length;
            x('key','--clearmodifiers','--delay','18','ctrl+v','Escape');
            x('key','--clearmodifiers','--delay','16','ctrl+Tab','ctrl+Tab','ctrl+End');
            x('type','--delay','28','nihao');await wait(200);x('key','space');await wait(130);
            x('key','ctrl+s');
            await check(()=>fs.readFileSync(source,'utf8')===original+'你好','mixed input and save');
            await check(()=>report.slice(start).includes('workspace results hits=64 files=64 ready=true'),'parallel scan');
            const segment=report.slice(start);
            const at=segment.indexOf('composing=true');
            assert(at>=0,'mixed preedit');
            if(at<segment.indexOf('workspace results hits=64 files=64 ready=true'))overlap++;
            times.push(...segment.split('\n').filter(s=>s.includes('composing=true')).map(s=>Number(/paint_us=(\d+)/.exec(s)?.[1])).filter(Number.isFinite));
            x('key','--delay','45','ctrl+z','ctrl+s');
            await check(()=>fs.readFileSync(source,'utf8')===original,'mixed undo and save');
        }
        assert(overlap>0,'search finished before all five IME attempts');
        assert.equal(fs.readFileSync(sibling,'utf8'),'def task():\n    return "文档"\n');
        assert(!report.includes('panicked'));
        console.log('PASS mixed search, tab switches, pinyin, BOM/CRLF save and undo',JSON.stringify({overlap,times}));
        run('fcitx5-remote','-c');
        const end=once(app,'exit');app.kill();await end;
        fs.rmSync(documents,{recursive:true});
    }
    const rounds=Number(process.env.VIOLET_IME_ROUNDS || 1);
    assert(Number.isSafeInteger(rounds) && rounds>0);
    for (let i=0;i<rounds;i++) {
        const csv=path.join(root,'input-'+i+'.csv');
        fs.writeFileSync(csv,'city,value\r\nold,3\r\n');
        app=spawn(process.env.VIOLET_BINARY||'target/release/violet',[csv],{env,stdio:['ignore','pipe','inherit']});
        let trace='';
        app.stdout.on('data',s=>trace+=s);
        // Focus immediately on first layout, while XIM negotiation may still
        // be running. A fixed startup delay hides the early-focus regression.
        for(let n=0;n<500 && !trace.includes('data viewport');n++) await wait(10);
        assert(trace.includes('data viewport'),trace.slice(-300));
        const grid=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        x('windowfocus','--sync',grid,'key','Down');await wait(250);
        x('key','Return');await wait(300);
        assert(!trace.includes('XIMClientError'),trace.slice(-1000));
        await activatePinyin(grid);
        x('type','--delay','80','nihao');await wait(300);x('key','space');await wait(350);
        run('fcitx5-remote','-c');await wait(180);
        x('key','Return');await wait(300);
        assert.equal(fs.readFileSync(csv,'utf8'),'city,value\r\nold,3\r\n');
        x('key','ctrl+s');await wait(500);
        assert.equal(fs.readFileSync(csv,'utf8'),'city,value\r\n你好,3\r\n');
        x('key','ctrl+z');await wait(200);x('key','ctrl+s');await wait(500);
        assert.equal(fs.readFileSync(csv,'utf8'),'city,value\r\nold,3\r\n');
        assert(!trace.includes('XIMClientError'),trace.slice(-1000));
        console.log('PASS Fcitx5 composition in CSV field, manual save and undo',i+1);
        const closed=once(app,'exit');app.kill();await closed;
    }
}finally{if(app?.exitCode===null)app.kill();if(ime.exitCode===null)ime.kill();}
