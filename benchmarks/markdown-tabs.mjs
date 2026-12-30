// Cycle actual tabs on the isolated Weston display. Do not edit the fixtures.
import assert from 'node:assert/strict';
import {spawn,execFileSync} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {setTimeout as wait} from 'node:timers/promises';
import {memory} from './residency.mjs';
import {fileURLToPath} from 'node:url';

export async function markdownTabs(root,env,candidates,rounds) {
    assert(process.env.XAUTHORITY?.includes('xvfb-run'));
    const x=(...args)=>execFileSync('xdotool',args,{encoding:'utf8'}).trim();
    const rows=[];
    const revisit=process.env.VIOLET_REVISIT==='1';
    const varied=process.env.VIOLET_VARIED==='1';
    const timedTab=process.env.VIOLET_TAB_INPUT==='1';
    const sender=fileURLToPath(new URL('./type-keys.py',import.meta.url));
    console.log('Markdown tabs',root);
    for (const paragraphs of process.env.VIOLET_MD_TABS.split(',').map(Number)) {
        assert(Number.isInteger(paragraphs) && paragraphs>0 && paragraphs<=20000);
        const dir=path.join(root,'notes-'+paragraphs);
        fs.mkdirSync(dir);
        const files=Array.from({length:10},(_,i)=>{
            const file=path.join(dir,'note-'+i+'.md');
            const text=Array.from({length:paragraphs},(_,j)=>
                '正文 '+(varied ? i+' / ' : '')+j+' **粗体** 和 [链接](example-'+i+'-'+j+'.md) 与 \u0060code\u0060。').join('\n\n');
            fs.writeFileSync(file,'# Note '+i+'\n\n'+text+'\n');
            return file;
        });
        const counts=revisit || process.env.VIOLET_TEN_ONLY==='1' ? [10] : [1,5,10];
        for(let round=0;round<rounds;round++)for(const count of counts) {
            for(const [build,bin] of round%2 ? candidates.toReversed() : candidates) {
                const app=spawn(bin,files.slice(0,count),{env});
                let log='',start,delay;
                const paints=[];
                for(const s of [app.stdout,app.stderr])s.on('data',b=>{
                    if (timedTab && b.includes('viewport shaped=')) paints.push(process.hrtime.bigint());
                    log+=b.toString().replace(/\x1b\[[\d;]*m/g,'');
                    if(start && delay===undefined && log.includes('viewport shaped=')) delay=performance.now()-start;
                });
                try {
                    await wait(1600);
                    assert.equal((log.match(/buffer ready/g)||[]).length,count,log.slice(-600));
                    const adapter=log.match(/Selected GPU adapter: ([^\n]+)/)?.[1];
                    assert(adapter && log.includes('editor ready'),log.slice(-600));
                    const id=x('search','--onlyvisible','--name','.*').split('\n').find(id=>x('getwindowgeometry',id).includes('1440x960'));
                    assert(id);x('windowfocus',id,'mousemove','--window',id,'680','455');await wait(150);
                    const result={paragraphs,round,count,build,adapter,opened:memory(app.pid),visits:[],frames:[],evictions:0};
                    if(revisit) {
                        for(let i=0;i<count;i++) {
                            x('key','ctrl+Tab');
                            await wait(320);
                        }
                        assert(!log.includes('projection evicted'));
                        result.revisit=true;
                        result.varied=varied;
                    }
                    if(count>1)for(let i=0;i<count;i++){
                        log='';delay=undefined;start=performance.now();
                        paints.length=0;
                        const key=timedTab?spawn('python3',['-B',sender,'--next-tab','30']):spawn('xdotool',['key','ctrl+Tab']);
                        let press='';
                        if (timedTab) key.stdout.on('data',line=>press+=line);
                        assert.equal((await once(key,'exit'))[0],0);await wait(320);
                        if (timedTab) {
                            assert(/^\d+$/.test(press.trim()));
                            const sent=BigInt(press.trim());
                            const first=paints.find(at=>at>=sent);
                            assert(first,'No document paint after Tab');
                            delay=Number(first-sent)/1e6;
                            result.timedTab=true;
                        }
                        assert(Number.isFinite(delay),log.slice(-500));
                        result.visits.push(+delay.toFixed(2));
                        const frames = [...log.matchAll(/viewport shaped=(\d+) grids=(\d+) paint_us=(\d+)/g)];
                        assert(frames.length,log.slice(-500));
                        result.frames.push(frames.map(m=>m.slice(1).map(Number)));
                        result.evictions+=(log.match(/projection evicted/g)||[]).length;
                        if(i===count-2)result.visited=memory(app.pid);
                    }
                    await wait(500);result.returned=memory(app.pid,true);
                    console.log(round,build,paragraphs,count,'PSS KiB',result.returned.pss,'evictions',result.evictions);rows.push(result);
                    // Preserve complete trials if the host ends a long test.
                    // The report generator only accepts the final JSON array.
                    fs.appendFileSync(path.join(root,'visits.jsonl'),JSON.stringify(result)+'\n');
                } finally {
                    if(app.exitCode===null && !app.signalCode){const done=once(app,'exit');app.kill();await done;}
                }
            }
        }
    }
    fs.writeFileSync(path.join(root,'md-tabs.json'),JSON.stringify(rows,null,2));
}
