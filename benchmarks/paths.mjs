// Compare two releases built from the same hot_paths example, one process per run.
import {execFileSync,spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
const binaries = [process.argv[2] || 'target/paths-baseline','target/release/examples/hot_paths'];
const scales = {s:1000,ms:1,'µs':1e-3,ns:1e-6};
const sha256 = binaries.map(file=>createHash('sha256').update(readFileSync(file)).digest('hex'));
const samples = {};
const peak_rss_kib = process.env.VIOLET_PATH_RSS === '1' ? {} : undefined;
for(const task of process.argv.length>3 ? process.argv.slice(3) : ['inline','md-edit','code-edit','load']) {
    const values = samples[task] = [[],[]];
    if(peak_rss_kib) peak_rss_kib[task] = [[],[]];
    for(let round=0; round<=7; round++) {
        for(const index of round%2 ? [1,0] : [0,1]) {
            let output;
            if (peak_rss_kib) {
                const run=spawnSync('/usr/bin/time',['-f','%M',binaries[index],task],{encoding:'utf8'});
                assert.equal(run.status,0,run.stderr);
                const peak=Number(run.stderr.trim().split('\n').at(-1));
                assert(Number.isFinite(peak) && peak>0);
                if(round) peak_rss_kib[task][index].push(peak);
                output=run.stdout.trim();
            } else {
                output = execFileSync(binaries[index],[task],{encoding:'utf8'}).trim();
            }
            const [,v,unit] = output.match(/ ([\d.]+)([µa-z]+)$/);
            if(round) values[index].push(+v*scales[unit]);
        }
    }
    console.log(task,values.map(a=>a.toSorted((x,y)=>x-y)[3]),'ms');
    if(peak_rss_kib) console.log(task,peak_rss_kib[task].map(a=>a.toSorted((x,y)=>x-y)[3]),'KiB peak RSS');
}
const root = mkdtempSync('target/bench-');
writeFileSync(root+'/paths.json',JSON.stringify({sha256,unit:'ms',samples,peak_rss_kib},null,2));
console.log(root);
