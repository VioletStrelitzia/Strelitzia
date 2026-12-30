import assert from 'node:assert/strict';
import {once} from 'node:events';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {PassThrough} from 'node:stream';
import test from 'node:test';
import {conditions, ScrollState} from './scroll-state.mjs';

function scratch(t) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'violet-state-test-'));
    t.after(() => fs.rmSync(root, {recursive:true}));
    return root;
}

test('state placement is the only initial workspace difference', t => {
    const root = scratch(t);
    assert.throws(() => new ScrollState(root, '../'));
    for (const mode of conditions) {
        const s = new ScrollState(root, mode);
        assert.equal(path.dirname(s.state) === s.workspace, mode === 'ready' || mode === 'inside');
        assert.equal(fs.existsSync(s.state), mode === 'ready');
        assert.equal(path.basename(s.workspace), 'notes');
        assert.equal(path.basename(s.state), 'profile');
        assert(s.state.startsWith(root + path.sep));
        s.begin();
        s.close();
    }
});

test('only relative frame receipts are retained, with no draft contents', async t => {
    const s = new ScrollState(scratch(t), 'outside');
    const stream = new PassThrough();
    s.observe(stream);
    stream.write('frame duration: 10ms\n');
    s.begin();
    t.after(() => s.close());
    const end = once(stream, 'end');
    stream.write('viewport shaped=4 grids=0 paint_us=250\nprivate text\nframe dura');
    stream.end('tion: 2.1ms\n');
    await end;
    const store = path.join(s.state, 'violet');
    fs.mkdirSync(store, {recursive:true});
    fs.writeFileSync(path.join(store, 'temporary.draft'), 'private contents');
    const result = s.finish([[4, 0, 250]], [2100]);
    assert(result.viewport_at_us[0] >= 0);
    assert(result.frame_at_us[0] >= result.viewport_at_us[0]);
    assert.doesNotMatch(JSON.stringify(result), /private|temporary|violet/);
});

test('a missing recovery file invalidates the control', t => {
    const s = new ScrollState(scratch(t), 'ready');
    s.begin();
    fs.mkdirSync(path.join(s.state, 'violet'));
    assert.throws(() => s.finish([], []), /recovery/);
});

test('content activity has a fixed count and leaves the file list unchanged', t => {
    const s = new ScrollState(scratch(t), 'content');
    const entries = fs.readdirSync(s.workspace);
    const store = path.join(s.state, 'violet');
    fs.mkdirSync(store, {recursive:true});
    fs.writeFileSync(path.join(store, 'temporary.draft'), 'fixture');
    let tick;
    t.mock.method(globalThis, 'setInterval', (action, ms) => {
        assert.equal(ms, 400);
        tick = action;
    });
    s.begin();
    t.after(() => s.close());
    for (let i = 0; i < 48; i++) tick();
    assert.equal(s.finish([], []).writes_at_us.length, 48);
    assert.deepEqual(fs.readdirSync(s.workspace), entries);
});
