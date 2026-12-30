// Native interaction and byte-for-byte checks, always on a private X server.
import {execFileSync, spawn} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {tmpdir} from 'node:os';
import {setTimeout as wait} from 'node:timers/promises';
import assert from 'node:assert/strict';
assert(process.env.XAUTHORITY?.includes('xvfb-run'));
const which = process.argv[2]?.replace(/^--/,'');
const suite = ['daily','authoring','trajectory','code','watch'].includes(which) ? which : 'data';
const base = fs.mkdtempSync(path.resolve('target/qa/'+suite+'-'));
console.log(suite[0].toUpperCase()+suite.slice(1)+' checks', base);
const x = (...args)=>execFileSync('xdotool', args,{encoding:'utf8',timeout:3000}).trim();
const key = async k=>{ x('key','--clearmodifiers',k); await wait(165); };
const clip = value=>execFileSync('xclip',['-selection','clipboard','-i'],{input:value,stdio:['pipe','ignore','ignore']});
const copy = async ()=>{ clip('sentinel'); await key('ctrl+c'); return execFileSync('xclip',['-selection','clipboard','-o'],{encoding:'utf8',timeout:2000}); };
const paste = async value=>{clip(value);await key('ctrl+v');};
const enabled = process.env.VIOLET_DATA_CASE;
async function check(name, original, test, settings = '', example = false, siblings = {}) {
    if(enabled && !name.includes(enabled)) return;
    if(process.env.VIOLET_EXAMPLES_ONLY && !example) return;
    const root=fs.mkdtempSync(path.join(base,'case-'));
    // Show a clean, named workspace in examples, independent of the parent Git checkout.
    const temporary=example ? fs.mkdtempSync(path.join(tmpdir(),'violet-example-')) : null;
    const workspace=temporary ? path.join(temporary,suite==='trajectory'?'Agent 记录':suite==='code'?'性能实验':suite==='daily'?'北岸观测站':'湖区观测') : root;
    if (temporary) fs.mkdirSync(workspace);
    const file=path.join(workspace,name);
    fs.mkdirSync(path.join(root,'violet'));
    fs.writeFileSync(file,original);
    for (const [other,contents] of Object.entries(siblings)) {
        fs.writeFileSync(path.join(workspace,other),contents);
    }
    fs.writeFileSync(path.join(root,'violet/settings.toml'),settings);
    const env={...process.env,XDG_RUNTIME_DIR:root,XDG_CONFIG_HOME:root,XDG_STATE_HOME:root,
        VK_DRIVER_FILES:'/usr/share/vulkan/icd.d/lvp_icd.json',VIOLET_TRACE:'1'};
    delete env.WAYLAND_DISPLAY;
    const args=[file,...Object.keys(siblings).filter(n=>n.endsWith('.md')).map(n=>path.join(workspace,n))];
    const exe=path.resolve(process.env.VIOLET_BINARY||'target/release/violet');
    const installs = process.env.VIOLET_MODULES && ['trajectory','authoring'].includes(suite);
    if(installs){
        execFileSync(exe,['--install-module','trajectory',path.resolve(process.env.VIOLET_MODULES,'trajectory.vmod')],{env,cwd:root,timeout:8000});
        assert.match(execFileSync(exe,['--modules'],{env,cwd:root,encoding:'utf8'}),/trajectory=Installed.*ssh=Not installed/);
    }
    let passed=false;
    const child=spawn(exe,args,{env,cwd:root});
    let log='';
    for(const s of [child.stdout,child.stderr]) s.on('data',b=>log+=b.toString().replace(/\x1b\[[\d;]*m/g,''));
    const until=async fn=>{
        for(let i=0; i<100 && child.exitCode===null; ++i){ if(fn()) return; await wait(50); }
        assert.fail('Timed out for '+name+' '+log.slice(-600));
    };
    try {
        await until(()=>log.includes('window drawn'));
        const id=x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        x('windowfocus', id);
        await key('ctrl+b');
        const shot=async tag=>{
            await wait(150);
            execFileSync('import',['-window',id,path.join(base,name+'-'+tag+'.png')]);
        };
        const save=async content=>{
            await key('ctrl+s');
            await until(()=>fs.readFileSync(file,'utf8')===content);
        };
        const checkEdit=async (input,raw,next,method='Return')=>{
            if(method) await key(method);
            await paste(input);
            await key('Return');
            assert.equal(fs.readFileSync(file,'utf8'),original);
            await save(original.replace(raw,next));
            await key('ctrl+z');
            await save(original);
            await key('ctrl+shift+z');
            await save(original.replace(raw,next));
            await key('ctrl+z');
            await save(original);
        };
        const data=()=>until(()=>log.includes('data viewport'));
        await test({id,shot,save,checkEdit,data,file,until,log:()=>log});
        assert.equal(child.exitCode,null);
        assert(!log.includes('panicked'),log.slice(-1000));
        passed=true;
        console.log('PASS', name);
    } catch(e) {
        const id = x('search','--onlyvisible','--name','^(Violet|Strelitzia)$').split('\n')[0];
        if(id) execFileSync('import',['-window',id,path.join(base,name+'-failed.png')]);
        fs.writeFileSync(path.join(base,name+'-failed.log'),log);
        console.log('Current bytes:',fs.readFileSync(file,'utf8').slice(0,200),'\n',log.slice(-800));
        throw e;
    } finally {
        if(child.exitCode===null && !child.signalCode) {const done=once(child,'exit');child.kill();await done;}
        if(temporary) fs.rmSync(temporary,{recursive:true});
        // Only this case's private installation. Keep failed fixtures intact.
        if (passed && installs && process.env.VIOLET_EPHEMERAL_FIXTURES!=='0') {
            const opts={env,cwd:root,encoding:'utf8',timeout:8000};
            execFileSync(exe,['--uninstall-module','trajectory'],opts);
            assert.match(execFileSync(exe,['--modules'],opts),/trajectory=Not installed.*ssh=Not installed/);
        }
    }
}
export {check, x, key, clip, copy, paste};
