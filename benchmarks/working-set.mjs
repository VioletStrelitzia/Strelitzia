// Keep the small, comparable part of each isolated Weston run. No app-side probes.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const [output,...directories] = process.argv.slice(2);
assert(output && directories.length, 'Expected OUTPUT.json BENCH_DIR...');
const report = {runs:[]};
const memory = s => [s.pss,s.anon,s.file,s.image_kib.code,s.image_kib.rodata,s.minor_faults,s.major_faults,s.threads];
const memoryColumns = 'pss_kib anon_kib file_kib code_kib rodata_kib minor major threads';
const median = a => {
    const sorted = a.toSorted((a,b)=>a-b);
    return (sorted[(a.length-1)>>1]+sorted[a.length>>1])/2;
};

for (const dir of directories) {
    const read = file => JSON.parse(fs.readFileSync(path.join(dir,file),'utf8'));
    const images = read('images.json');
    report.images ??= images;
    assert.deepEqual(images,report.images, `Different executables: ${dir}`);
    const files = ['results.json','md-tabs.json','viewport.json'].filter(f=>fs.existsSync(path.join(dir,f)));
    assert.equal(files.length,1,`Expected one finished run in ${dir}`);
    const rows = read(files[0]);
    assert(rows.length && rows[0].adapter,`Missing GPU adapter: ${dir}`);
    report.adapter ??= rows[0].adapter;
    const run = {source:path.basename(dir),samples:[]};
    for (const row of rows) {
        assert.equal(row.adapter,report.adapter,`Different GPU: ${dir}`);
        assert(Object.hasOwn(images,row.build));
        const add = (task,columns,values) => {
            run.columns ??= `task build round ${columns}`;
            assert.equal(run.columns,`task build round ${columns}`);
            assert(values.every(Number.isFinite),`Missing metric: ${dir} ${task}`);
            run.samples.push([task,row.build,row.round??0,...values]);
        };
        if (files[0]==='results.json') {
            if(row.executable_pages_before!==undefined) {
                assert.equal(row.executable_pages_before,0);
                run.executable_pages_before=0;
            }
            if (row.round===0) continue; // Only startup runs have a warm-up.
            if(typeof row.loader_in_process==='boolean') (run.loader_in_process??=[]).push(row.loader_in_process);
            if(row.toggle) run.toggle=row.toggle;
            if(Number.isFinite(row.file_load_us)) {
                run.reads_us??={columns:'task build round queued_us ready_us',samples:[]};
                run.reads_us.samples.push([row.task,row.build,row.round,row.file_queue_us,row.file_load_us]);
            }
            if(row.new_catalog_bytes!==undefined) (run.new_catalog_bytes??=[]).push(row.new_catalog_bytes);
            if(row.fresh_cache_home) (run.driver_cache_files??=[]).push(row.driver_cache_files);
            if (typeof row.swap === 'number') (run.swap_pss_kib ??= []).push(row.swap);
            if (row.idle_cpu_pct!==undefined) {
                if (Number.isFinite(row.swap)) {
                    add(row.task,`idle_ms cpu_pct ${memoryColumns} swap_pss_kib`,[row.idle_ms,row.idle_cpu_pct,...memory(row),row.swap]);
                } else {
                    add(row.task,`idle_ms cpu_pct ${memoryColumns}`,[row.idle_ms,row.idle_cpu_pct,...memory(row)]);
                }
            } else {
                add(row.task,`paint_ms ready_ms ${memoryColumns}`,[row.paint_ms,row.editable_ms??row.paint_ms,...memory(row)]);
                // Same order as samples. These instants use the application's
                // clock, while paint_ms and ready_ms include process launch.
                if (row.stage_ms) {
                    const labels=['opening window','window ready','fonts ready','workspace attached',
                        'buffer ready','first document paint','root entries painted','editor ready'];
                    run.stages_ms ??= {labels:["task","build","round",...labels],samples:[]};
                    run.stages_ms.samples.push([row.task,row.build,row.round,...labels.map(k=>row.stage_ms[k]??null)]);
                }
            }
        } else if (files[0]==='md-tabs.json') {
            if (row.timedTab) run.timed_tab=true;
            if (typeof row.returned.swap === 'number') (run.swap_pss_kib ??= []).push(row.returned.swap);
            assert.equal(row.visits.length,row.count===1 ? 0 : row.count);
            add(`${row.count}x${row.paragraphs}`,`evictions ${memoryColumns} switch_ms...`,
                [row.evictions,...memory(row.returned),...row.visits]);
            if (!row.revisit && row.frames) {
                assert.equal(row.visits.length,row.frames.length);
                run.callbacks??={columns:'build round task index callbacks shaped paint_sum_us',samples:[]};
                row.frames.forEach((frames,i)=>{
                    assert(frames.length);
                    const sum = column => frames.reduce((v,f)=>v+f[column],0);
                    run.callbacks.samples.push([row.build,row.round,`${row.count}x${row.paragraphs}`,i+1,frames.length,sum(0),sum(2)]);
                });
            }
            if (row.revisit) {
                run.revisit ??= {varied:row.varied,columns:'build round visit callbacks shaped_total paint_total_us',samples:[]};
                assert.equal(run.revisit.varied, row.varied);
                assert.equal(row.frames.length,row.count);
                row.frames.forEach((frames,i)=>{
                    const sum = column => frames.reduce((v,f)=>v+f[column],0);
                    run.revisit.samples.push([row.build,row.round,i+1,frames.length,sum(0),sum(2)]);
                });
            }
        } else {
            const times = (row.frame_us ?? [...row.insert,...row.erase].filter(s=>s[0]>0).map(s=>s[2])).toSorted((a,b)=>a-b);
            const stats=[times.length,median(times),times[Math.ceil(times.length*.99)-1]];
            if (row.formulas) {
                add('math-scroll','frames median_us p99_us formulas',[...stats,row.formulas]);
            } else {
                add(row.frame_us?'scroll':'typing','frames median_us p99_us cursor_shaped',
                    [...stats,row.cursor.reduce((sum,s)=>sum+s[0],0)]);
            }
            if (row.insert_frame_us && row.erase_frame_us) {
                const draw=[...row.insert_frame_us,...row.erase_frame_us].sort((a,b)=>a-b);
                run.typing_draw??={columns:'build frames median_us p99_us pss_before_kib pss_after_kib',samples:[]};
                run.typing_draw.samples.push([row.build,draw.length,median(draw),draw[Math.ceil(draw.length*.99)-1],
                    row.initial_pss_kib,row.final_pss_kib]);
            }
            if(row.frame_us && row.scroll?.length) {
                const view=row.scroll.map(s=>s[2]).toSorted((a,b)=>a-b);
                run.viewport??={columns:'build callbacks shaped grids median_us p99_us pss_before_kib pss_after_kib',samples:[]};
                run.viewport.samples.push([row.build,view.length,row.scroll.reduce((n,s)=>n+s[0],0),
                    row.scroll.reduce((n,s)=>n+s[1],0),median(view),view[Math.ceil(view.length*.99)-1],row.initial_pss_kib,row.final_pss_kib]);
            }
        }
    }
    assert(run.samples.length,`No measured samples: ${dir}`);
    report.runs.push(run);
    for (const group of Map.groupBy(run.samples, s=>`${s[0]} ${s[1]}`).values()) {
        const columns = run.columns.split(' ');
        const visits = columns.at(-1)==='switch_ms...';
        if (visits) columns.pop();
        const summary = columns.slice(3).map((name,i)=>`${name}=${+median(group.map(s=>s[i+3])).toFixed(3)}`);
        const times = visits && group.flatMap(s=>s.slice(columns.length));
        if (times.length) summary.push(`switch_ms=${median(times).toFixed(3)}`);
        console.log(run.source,...group[0].slice(0,2),...summary);
    }
}
fs.writeFileSync(output,JSON.stringify(report)+'\n',{flag:'wx'});
