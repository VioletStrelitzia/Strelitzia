// Callgrind marks functions used during startup. Keep the linker's original
// address order within each group instead of sorting by call count.
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {crc32} from 'node:zlib';
import {planPages,verifyPages} from './startup-pages.mjs';

const [image, directory, mode] = process.argv.slice(2);
assert(image && directory && (!mode || mode==='--check'), 'Expected BINARY PROFILE_DIR [--check] or BINARY --symbols');
const order = path.join(directory, 'startup.order');
const run = promisify(execFile);
async function symbols(file) {
    const {stdout} = await run('nm', ['-nS', '--defined-only', file], {
        encoding:'utf8', maxBuffer:64 << 20,
    });
    return stdout;
}
async function buildID(file) {
    const {stdout} = await run('readelf', ['-n', file], {env:{...process.env, LC_ALL:'C'}});
    const id = /Build ID: ([0-9a-f]+)/.exec(stdout)?.[1];
    assert(id, `Missing ELF build ID in ${file}`);
    return id;
}
// 'verify packed' separates the symbol table before collecting Callgrind traces.
// Never use a stale sidecar, including when Cargo reuses a stripped executable.
let stdout = await symbols(image);
if (!stdout.trim()) {
    const debug = image + '.debug';
    assert.equal(await buildID(debug), await buildID(image), 'Debug file belongs to a different ELF');
    const {stdout: dump} = await run('readelf', ['-x', '.gnu_debuglink', image]);
    const name = Buffer.from(path.basename(debug) + '\0');
    const expected = Buffer.alloc(Math.ceil(name.length / 4) * 4 + 4);
    name.copy(expected);
    expected.writeUInt32LE(crc32(fs.readFileSync(debug)), expected.length - 4);
    const bytes = [...dump.matchAll(/^\s*0x[\da-f]+ ((?:[\da-f]{8} ?){1,4})/gm)]
        .map(m => m[1].replaceAll(' ', '')).join('');
    assert.equal(bytes, expected.toString('hex'), 'Stale or invalid ELF debug link');
    stdout = await symbols(debug);
}
// Local symbols may occur in several codegen units. Count each name once.
const sizes = new Map([...stdout.matchAll(/^[a-f0-9]+ ([a-f0-9]+) [tT] (_R\S+|_start|main)$/gm)]
    .map(([,size,name])=>[name,parseInt(size,16)]));
const functions = new Set(sizes.keys());
assert(functions.size, 'No Rust text symbols in executable or matching debug file');
if (directory === '--symbols') {
    assert(stdout.includes('violet_workspace'), 'No Violet workspace symbols');
    console.log(`Verified ${functions.size} text symbols`);
    process.exit(0);
}
if (mode === '--check') {
    const expected = fs.readFileSync(order,'utf8').trim().split('\n');
    const selected = new Set(expected);
    const actual = [...functions].filter(name=>selected.has(name));
    assert(actual.length===expected.length, 'Missing startup symbols; retrain');
    assert(actual.every((name,i)=>name===expected[i]), 'Linker did not apply startup order');
    await verifyPages(image,directory);
    console.log(`Verified layout of ${actual.length} startup symbols`);
    process.exit(0);
}
const images = JSON.parse(fs.readFileSync(path.join(directory, 'images.json'), 'utf8'));
assert.equal(createHash('sha256').update(fs.readFileSync(image)).digest('hex'),
    images.current.sha256, 'Training traces belong to a different executable');
const used = new Set();
for (let i=0; i<3; i++) {
    const trace = fs.readFileSync(path.join(directory,`calls-${i}`),'utf8');
    assert(/^totals: [1-9]/m.test(trace), 'Incomplete profile');
    const hits = new Set([...trace.matchAll(/^fn=(_R\S+)$/gm)].map(m=>m[1]));
    let matched = 0;
    for (const name of functions) {
        if (hits.has(name)) {
            used.add(name);
            matched++;
        }
    }
    assert(hits.size>0 && matched>hits.size*0.9,'Profile does not match this build');
    console.log(`calls-${i}: ${matched} matched; ${used.size} cumulative`);
}
// Place the ELF entry points and common Rust startup path in one contiguous
// prefix. Until main runs no application read-ahead hints can have been issued.
const ordered = new Set();
const bootPath = path.join(directory, 'calls-boot');
if (fs.existsSync(bootPath)) {
    const trace = fs.readFileSync(bootPath,'utf8');
    assert(/^totals: [1-9]/m.test(trace),'Incomplete loader profile');
    const entry = new Set([...trace.matchAll(/^fn=(_R\S+)$/gm)].map(m=>m[1]));
    for (const name of ['_start','main']) if (functions.has(name)) ordered.add(name);
    for (const name of used) if (entry.has(name)) ordered.add(name);
    assert(ordered.size>2,'No common startup functions');
    console.log('Bootstrap symbols:', ordered.size);
}
for (const name of used) ordered.add(name);
await planPages(image,directory,[...ordered].reduce((n,key)=>n+sizes.get(key),0));
fs.writeFileSync(order,[...ordered].join('\n')+'\n',{flag:'wx'});
console.log('Symbol order:',order);
