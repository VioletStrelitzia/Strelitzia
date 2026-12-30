// Linux process snapshots, sampled outside the timed path. All sizes in KiB.
import fs from 'node:fs';
import path from 'node:path';

export function memory(pid, detailed=false) {
    const proc = `/proc/${pid}`;
    const read = name => fs.readFileSync(`${proc}/${name}`, 'utf8');
    const sizes = Object.fromEntries([...read('smaps_rollup').matchAll(/^(\w+):\s+(\d+) kB$/gm)]
        .map(([,name,value]) => [name,Number(value)]));
    const state = {pss:sizes.Pss, anon:sizes.Pss_Anon, file:sizes.Pss_File, shmem:sizes.Pss_Shmem,
        rss:sizes.Rss, private_dirty:sizes.Private_Dirty, swap:sizes.SwapPss};
    if (!Number.isFinite(state.pss)) throw Error('Missing smaps_rollup for '+pid);
    if (!detailed) return state;
    const image = fs.readlinkSync(`${proc}/exe`);
    const groups = new Map();
    const sections = state.image_kib = {};
    let name, section;
    for (const line of read('smaps').split('\n')) {
        if (/^[0-9a-f]+-/.test(line)) {
            const [,perms,offset,,, ...parts] = line.split(/\s+/);
            const file = parts.join(' ');
            name = path.basename(file) || 'anonymous';
            section = file!==image ? null : perms.includes('x') ? 'code' :
                perms.includes('w') ? 'data' : parseInt(offset,16) ? 'relro' : 'rodata';
        } else if (line.startsWith('Pss:')) {
            const kib = Number(line.split(/\s+/)[1]);
            groups.set(name,(groups.get(name)||0)+kib);
            if (section) sections[section] = (sections[section]||0)+kib;
        }
    }
    const stat = read('stat').split(') ').at(-1).split(' ');
    state.minor_faults = Number(stat[7]);
    state.major_faults = Number(stat[9]);
    state.heap_kib = groups.get('[heap]') || 0;
    state.pss_kib = Object.fromEntries([...groups].sort((a,b)=>b[1]-a[1]).slice(0,14));
    const tasks = fs.readdirSync(`${proc}/task`);
    state.threads = tasks.length;
    const names = new Map();
    for (const tid of tasks) {
        try {
            const name = read(`task/${tid}/comm`).trim().replace(/\d+$/,'#');
            names.set(name,(names.get(name)||0)+1);
        } catch (e) {
            if (e.code!=='ENOENT' && e.code!=='ESRCH') throw e;
        }
    }
    state.thread_groups = Object.fromEntries(names);
    return state;
}
