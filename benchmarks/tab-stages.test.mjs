import assert from 'node:assert/strict';
import test from 'node:test';
import {Readable} from 'node:stream';
import {once} from 'node:events';
import {stageEnvironment, TabStages} from './tab-stages.mjs';

test('only isolated tabs with the timestamped sender enable the probe', () => {
    const env = {XAUTHORITY: '/tmp/xvfb-run.fixture', WAYLAND_DISPLAY: 'violet-test'};
    for (const bad of [{...env, DISPLAY: ':1'}, {...env, WAYLAND_DISPLAY: 'other'}, {}]) {
        assert.throws(() => stageEnvironment(bad, true));
    }
    assert.throws(() => stageEnvironment(env, false));
    assert.equal(stageEnvironment(env, true).WAYLAND_DEBUG, 'client');
    assert.equal(env.WAYLAND_DEBUG, undefined);
    assert.throws(() => stageEnvironment({...env, VIOLET_TAB_HOLD_MS:'2000'}, true));
    assert.throws(() => stageEnvironment({...env, VIOLET_TAB_HOLD_MS:'-1'}, true));
    assert.equal(stageEnvironment({...env, VIOLET_TAB_HOLD_MS:'50'}, true).VIOLET_TAB_HOLD_MS, '50');
});

const down = '[   1000.250] wl_keyboard#14.key(1, 2, 3, 1)';
const up = '[   1000.251] wl_keyboard#14.key(1, 2, 3, 0)';
const viewport = '1970-01-01T00:00:01.001900Z viewport shaped=0 grids=0 paint_us=400';
const sender = '1000000000 8000000000';

test('pair only the second synthetic press, preserve all post-Tab frame times', () => {
    const s = new TabStages(process.pid);
    s.begin();
    s.line('[970.125] wl_keyboard#14.key(1, 2, 3, 1)');
    s.line(viewport, 970125000n);
    s.line('frame duration: 2ms', 970126000n);
    s.line(down);
    s.line(up);
    s.line(viewport.replace('01.001900Z', '08.001900Z'), 1002000000n);
    s.line('frame duration: 2.5ms', 1003000000n);
    s.line('frame duration: 740µs', 1004000000n);
    const stage = s.finish(sender);
    assert.deepEqual(stage.entries, [[250, 1250, 400, 100]]);
    assert.deepEqual(stage.frame_us, [2500, 740]);
    assert.equal(stage.clock, 'monotonic');
    assert.equal(stage.latency_us, 2000);
    assert(!JSON.stringify(stage).includes('keyboard'));
});

test('a missing or extra key and an absent viewport cannot produce a sample', () => {
    for (const count of [0, 1, 2, 3]) {
        const s = new TabStages(process.pid);
        s.begin();
        for (let i = 0; i < count; i++) s.line(down);
        assert.throws(() => s.finish(sender));
    }
});

test('fragmented protocol and arbitrary diagnostic text are discarded', async () => {
    const s = new TabStages(process.pid);
    const stream = Readable.from(['other\nwl_key', 'board#4.key private\nbuffer rea', 'dy\n']);
    const tokens = [];
    s.observe(stream, t => tokens.push(t));
    await once(stream, 'end');
    assert.deepEqual(tokens, ['buffer ready']);
});

test('unmeasured synchronous draws retain latency with no invented frame time', () => {
    const s = new TabStages(process.pid);
    s.begin();
    s.line('[970.125] wl_keyboard#14.key(1, 2, 3, 1)');
    s.line(down);
    s.line(viewport.replace('01.001900Z', '08.001900Z'), 1002000000n);
    const timing = s.finish(sender);
    assert.equal(timing.latency_us, 2000);
    assert.deepEqual(timing.frame_us, []);
});
