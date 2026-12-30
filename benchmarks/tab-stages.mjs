// Synthetic Ctrl+Tab on our nested Weston only. Keep times and frame counts,
// never protocol messages, key codes, absolute timestamps or document text.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {createInterface} from 'node:readline';
import {dispatchUs, phases, traceUs} from './input-stages.mjs';

export function stageEnvironment(env, timed) {
    assert(timed && env.WAYLAND_DISPLAY === 'violet-test' && !env.DISPLAY
        && env.XAUTHORITY?.includes('xvfb-run'), 'Private timed Weston session required');
    assert.match(env.VIOLET_TAB_HOLD_MS ?? '0', /^(?:[0-9]{1,2}|100)$/);
    return {...env, WAYLAND_DEBUG: 'client', GPUI_MEASUREMENTS: '1'};
}

function cpu(pid) {
    // Only the launched child's last processor, after recording the timestamp.
    const stat = fs.readFileSync('/proc/' + pid + '/stat', 'utf8');
    const id = Number(stat.split(') ').at(-1).split(' ')[36]);
    assert(Number.isInteger(id) && id >= 0);
    return id;
}

export class TabStages {
    constructor(pid) {
        this.pid = pid;
        this.active = false;
    }

    observe(stream, token) {
        const reader = createInterface({input: stream, crlfDelay: Infinity});
        reader.on('line', line => {
            const marker = this.line(line);
            if (marker) token(marker);
        });
    }

    begin() {
        assert(!this.active);
        this.active = true;
        this.dispatch = [];
        this.paints = [];
        this.frames = [];
    }

    line(line, now = process.hrtime.bigint()) {
        if (line.includes('wl_keyboard')) {
            if (this.active) {
                const time = dispatchUs(line);
                if (time !== null) this.dispatch.push(time);
            }
            return;
        }
        const clean = line.replace(/\x1b\[[\d;]*m/g, '');
        const paint = clean.match(/viewport shaped=(\d+) grids=(\d+) paint_us=(\d+)/);
        if (paint) {
            if (this.active) this.paints.push({
                now, trace: traceUs(clean), duration: Number(paint[3]),
                cpu: cpu(this.pid),
            });
            return paint[0];
        }
        if (this.active) {
            const timing = clean.match(/frame duration: ([\d.]+)(ns|µs|ms|s)\b/);
            if (timing) {
                const us = Number(timing[1]) * ({ns: 0.001, 'µs': 1, ms: 1000, s: 1e6})[timing[2]];
                assert(Number.isFinite(us));
                this.frames.push({now, us});
            }
        }
        return clean.match(/buffer ready|editor ready|projection evicted|Selected GPU adapter: [^\n]+/)?.[0];
    }

    finish(stamp) {
        assert(this.active);
        this.active = false;
        assert.match(stamp.trim(), /^\d+ \d+$/);
        const [sent, wall] = stamp.trim().split(' ').map(BigInt);
        // The separate sender presses Control first and reports the two
        // clocks immediately before Tab. Reject extra or missing events.
        assert.equal(this.dispatch.length, 2, 'Expected exactly Control and Tab');
        const paint = this.paints.find(record => record.now >= sent);
        assert(paint && paint.trace !== null, 'No timestamped viewport after Tab');
        const latency = Number(paint.now - sent) / 1000;
        const split = phases([sent], [wall], [this.dispatch[1]], [paint.duration],
            [paint.trace], [latency]);
        // A caret tick or background redraw can produce a second frame.
        // Keep all timings in the window. Do not attribute an arbitrary
        // frame to Tab or sum the overlapping draw and latency intervals.
        const draws = this.frames.filter(f => f.now >= sent).map(f => f.us);
        // GPUI can also synchronously draw a dirty view while dispatching
        // key-up. Only its scheduled frame callback logs 'frame duration'.
        // An empty array means there were no scheduled frame measurements.
        return {
            ...split, latency_us: latency, last_cpu: paint.cpu, frame_us: draws,
        };
    }
}
