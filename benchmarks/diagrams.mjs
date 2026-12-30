// Compare full font discovery with the same restricted lookup used by the editor.
import assert from 'node:assert/strict';
import {execFile} from 'node:child_process';
import {createHash} from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import {promisify} from 'node:util';

const run = promisify(execFile);
const root = await fs.mkdtemp(path.resolve('target/bench-'));
const config = path.join(root, 'fonts.conf');
const fonts = '/usr/share/fonts/opentype/noto';
await fs.access(path.join(fonts, 'NotoSansCJK-Regular.ttc'));
await fs.writeFile(config, '<fontconfig><dir>' + fonts + '</dir></fontconfig>');
const source = await fs.readFile('docs/example/Diagrams.md', 'utf8');
const examples = [...source.matchAll(/^```mermaid\n([\s\S]*?)^```$/gm)];
const names = ['flow', 'sequence', 'pie'];
assert.equal(examples.length, names.length);
const results = {};
for (const [index, [, source]] of examples.entries()) {
    for (const dark of [true, false]) {
        const name = names[index] + (dark ? '-dark' : '-light');
        const times = [[], []];
        let sha;
        for (let round = 0; round <= 7; round++) {
            for (const variant of [round % 2, 1 - round % 2]) {
                const env = {...process.env};
                delete env.HOME;
                delete env.XDG_CACHE_HOME;
                delete env.FONTCONFIG_FILE;
                if (variant) env.FONTCONFIG_FILE = config;
                const start = performance.now();
                const child = run('target/release/violet', ['--render-mermaid'], {
                    env, maxBuffer: 16 << 20, encoding: 'buffer', timeout: 5000,
                });
                child.child.stdin.end(String.fromCharCode(+dark) + source.trim());
                const {stdout} = await child;
                const elapsed = performance.now() - start;
                const digest = createHash('sha256').update(stdout).digest('hex');
                sha ??= digest;
                assert.equal(digest, sha, name + ': pixels or dimensions changed');
                if (round) times[variant].push(+elapsed.toFixed(3));
            }
        }
        console.log(name, times.map(a => a.toSorted((x, y) => x - y)[3]), 'ms');
        results[name] = {times, sha};
    }
}
await fs.writeFile(path.join(root, 'diagram-fonts.json'), JSON.stringify(results, null, 2));
console.log(root);
