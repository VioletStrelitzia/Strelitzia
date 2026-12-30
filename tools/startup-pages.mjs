// File offsets only. Training samples the freshly launched child, never
// other processes, and retains neither virtual addresses nor physical frames.
import fs from 'node:fs';
import path from 'node:path';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
const page = 4096;
const block = 128 << 10;
const run = promisify(execFile);

export function recordPages(pid, includeCode=false) {
    if (process.platform !== 'linux' || process.arch !== 'x64') return [];
    const proc = '/proc/' + pid;
    const image = fs.readlinkSync(proc + '/exe');
    const offsets = [];
    const fd = fs.openSync(proc + '/pagemap', 'r');
    try {
        const maps = fs.readFileSync(proc + '/maps', 'utf8');
        for (const line of maps.split('\n')) {
            const entry = /^([\da-f]+)-([\da-f]+) (r-[x-]p) ([\da-f]+) \S+ \d+ +(.+)$/.exec(line);
            if (!entry || entry[5] !== image || (!includeCode && entry[3] !== 'r--p')) continue;
            const [start,end,base] = [entry[1],entry[2],entry[4]].map(s=>parseInt(s,16));
            const bytes = Buffer.alloc((end-start)/page*8);
            assert.equal(fs.readSync(fd,bytes,0,bytes.length,start/page*8),bytes.length);
            for (let i=7;i<bytes.length;i+=8) {
                if (bytes[i] & 128) offsets.push(base+((i-7)/8)*page);
            }
        }
    } finally {
        fs.closeSync(fd);
    }
    return offsets;
}

async function sections(image) {
    const {stdout:text} = await run('readelf',['-SW',image],{encoding:'utf8',env:{...process.env,LC_ALL:'C'}});
    const section = name => {
        const row = text.split('\n').find(l=>l.includes(' .'+name+' '));
        const [,offset,size] = row.match(/PROGBITS\s+[\da-f]+\s+([\da-f]+)\s+([\da-f]+)/);
        const start = parseInt(offset,16);
        return [start,start+parseInt(size,16)];
    };
    return {ro:section('rodata'),code:section('text')};
}

// LLD puts the ordered functions at the front of .text. The read-only data
// stays in its original order. Restrict hints to dense parts of those two
// sections, with a hard cap on total work even for unusual build profiles.
export async function planPages(image, directory, hotBytes) {
    const input = path.join(directory,'data-pages.json');
    if (!fs.existsSync(input)) return;
    const samples = JSON.parse(fs.readFileSync(input));
    if (!samples.length || !samples.every(s=>s.length)) return;
    const {ro,code} = await sections(image);
    const ranks = new Map();
    for (const sample of samples) {
        for (const offset of new Set(sample)) {
            if (!Number.isSafeInteger(offset) || offset<ro[0] || offset>=ro[1]) continue;
            const b = Math.floor(offset/block);
            ranks.set(b,1+(ranks.get(b)||0));
        }
    }
    const plan = [];
    const last = Math.min(code[1], code[0]+hotBytes+block);
    for (let b=Math.floor(code[0]/block); b*block<last; b++) plan[b]='t';
    const ranked = [...ranks].sort(([a,x],[b,y])=>y-x||a-b);
    let left=112-plan.filter(Boolean).length;
    for (const [b,hits] of ranked) {
        if (left<=0 || hits<8*samples.length) break;
        plan[b]='r';
        left--;
    }
    if (plan.length>512 || left<0) return;
    const hints=Array.from(plan,x=>x||'.').join('');
    fs.writeFileSync(path.join(directory,'startup.pages'),hints+'\n',{flag:'wx'});
    console.log('Startup read-ahead (KiB)',plan.filter(Boolean).length*block/1024);
}

// Native execution can touch code not seen under Callgrind, e.g. vector
// routines and driver-specific paths. Revisit the *already ordered* image
// and spend only unused slots. Do not widen the contiguous residency probe.
export async function refinePages(image, previous, directory, samples) {
    assert(samples.length===3 && samples.every(s=>s.length), 'Missing native page samples');
    await verifyPages(image,previous);
    const plan=[...fs.readFileSync(path.join(previous,'startup.pages'),'utf8').trim().padEnd(512,'.')];
    const {ro,code}=await sections(image);
    const weights=new Map();
    for(const sample of samples) {
        for(const offset of new Set(sample)) {
            if(!Number.isSafeInteger(offset)) continue;
            const b=Math.floor(offset/block);
            if(plan[b]!=='.') continue;
            const kind=offset>=ro[0] && offset<ro[1] ? 'r' :
                offset>=code[0] && offset<code[1] ? 'x' : null;
            if(!kind) continue;
            const row=weights.get(b) || {b,kind,count:0};
            row.count++;
            weights.set(b,row);
        }
    }
    const before=plan.filter(x=>x!=='.').length;
    let left=112-before;
    for(const {b,kind,count} of [...weights.values()].sort((a,b)=>b.count-a.count||a.b-b.b)) {
        if(left<=0 || count<8*samples.length) break;
        plan[b]=kind;
        left--;
    }
    const hints=plan.join('').replace(/\.+$/,'');
    assert(hints.length<=512 && hints.includes('t'));
    fs.copyFileSync(path.join(previous,'startup.order'),path.join(directory,'startup.order'),fs.constants.COPYFILE_EXCL);
    fs.writeFileSync(path.join(directory,'startup.pages'),hints+'\n',{flag:'wx'});
    console.log('Native hints added (KiB)',(112-before-left)*block/1024);
}

export async function verifyPages(image, directory) {
    const file = path.join(directory,'startup.pages');
    if (!fs.existsSync(file)) return;
    const plan=fs.readFileSync(file,'utf8').trim();
    assert(/^[.rtx]{1,512}$/.test(plan) && plan.replaceAll('.','').length<=112);
    const {ro,code}=await sections(image);
    for (const [b,kind] of [...plan].entries()) {
        if (kind==='.') continue;
        const [start,end]=kind==='r'?ro:code;
        assert(b*block<end && (b+1)*block>start, 'Stale startup page layout, retrain');
    }
    assert(fs.readFileSync(image).includes(plan),'Startup plan missing in executable');
}

// Changing a Rust compile-time constant between profiling and linking changes
// LLVM's local symbol names. Supply the same fixed-size external symbol in
// both builds instead. Only data is generated, never executable instructions.
if (process.argv[2] === '--object') {
    const folder=process.argv[3];
    const file=folder && path.join(folder,'startup.pages');
    const plan=file && fs.existsSync(file) ? fs.readFileSync(file,'utf8').trim() : '';
    assert(/^[.rtx]{0,512}$/.test(plan) && plan.replaceAll('.','').length<=112);
    const input=[
        '.section .rodata.violet,"a",@progbits',
        '.globl violet_startup_plan',
        '.hidden violet_startup_plan',
        '.type violet_startup_plan,@object',
        'violet_startup_plan:',
        '.ascii "' + plan.padEnd(512,'.') + '"',
        '.size violet_startup_plan,512',
        '.section .note.GNU-stack,"",@progbits','',
    ].join('\n');
    const dir='target/startup';
    fs.mkdirSync(dir,{recursive:true});
    const output=path.join(dir,createHash('sha256').update(input).digest('hex')+'.o');
    const tmp=fs.mkdtempSync(path.join(dir,'build-'));
    try {
        const source=path.join(tmp,'plan.s');
        fs.writeFileSync(source,input,{flag:'wx'});
        await run('cc',['-c','-o',path.join(tmp,'plan.o'),source],{timeout:15000});
        fs.renameSync(path.join(tmp,'plan.o'),output);
    } finally {
        fs.rmSync(tmp,{recursive:true,force:true});
    }
    console.log(output);
}
