// A diagnostic-only workspace for the scroll benchmark. Check whether creating
// the draft directory inside a watched workspace schedules additional frames.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {createInterface} from 'node:readline';

export const conditions = ['inside', 'outside', 'ready', 'later', 'content'];

export class ScrollState {
    constructor(root, mode) {
        assert(conditions.includes(mode));
        const sandbox = fs.mkdtempSync(path.join(root, 'scroll-'));
        this.workspace = path.join(sandbox, 'notes');
        fs.mkdirSync(this.workspace);
        this.state = path.join(
            mode === 'inside' || mode === 'ready' ? this.workspace : sandbox,
            'profile',
        );
        if (mode === 'ready') fs.mkdirSync(this.state);
        if (mode === 'content') {
            this.stream = path.join(this.workspace, 'stream.txt');
            fs.writeFileSync(this.stream, '', {flag: 'wx'});
        }
        this.result = {
            mode,
            folder_events: [],
            viewport_at_us: [],
            frame_at_us: [],
        };
    }

    elapsed() {
        return Math.round(Number(process.hrtime.bigint() - this.start) / 1000);
    }

    observe(stream) {
        // Record only receipt times relative to the first wheel command.
        const lines = createInterface({input: stream, crlfDelay: Infinity});
        lines.on('line', line => {
            if (this.start === undefined) return;
            if (/viewport shaped=\d+ grids=\d+ paint_us=\d+/.test(line))
                this.result.viewport_at_us.push(this.elapsed());
            if (/frame duration: [\d.]+(?:ns|µs|ms|s)\b/.test(line))
                this.result.frame_at_us.push(this.elapsed());
        });
    }

    begin() {
        assert(!this.watcher);
        this.start = process.hrtime.bigint();
        this.epoch = Date.now();
        this.watcher = fs.watch(this.workspace, (operation, name) => {
            if (operation === 'rename' && (name === 'profile' || name === 'extra')) {
                this.result.folder_events.push({name, at_us: this.elapsed()});
            }
        });
        if (this.stream) {
            // An existing file receives writes. No directory entries change.
            const writes = this.result.writes_at_us = [];
            this.interval = setInterval(() => {
                fs.appendFileSync(this.stream, 'event\n');
                writes.push(this.elapsed());
                if (writes.length === 48) clearInterval(this.interval);
            }, 400);
        }
        if (this.result.mode === 'later') {
            // Identical to the outside case until this unrelated folder appears.
            this.timer = setTimeout(() => {
                fs.mkdirSync(path.join(this.workspace, 'extra'));
                this.result.injected_at_us = this.elapsed();
            }, 3000);
        }
    }

    finish(rows, frames) {
        this.close();
        if (this.stream) {
            assert.equal(this.result.writes_at_us.length, 48, 'Incomplete file activity');
            assert.equal(fs.readFileSync(this.stream, 'utf8'), 'event\n'.repeat(48));
        }
        const drafts = path.join(this.state, 'violet');
        const files = fs.readdirSync(drafts).filter(f => f.endsWith('.draft'));
        assert.equal(files.length, 1, 'Expected one synthetic recovery file');
        const draft = fs.statSync(path.join(drafts, files[0]));
        assert(draft.isFile() && draft.size > 0);
        this.result.draft_after_start_ms = Math.round(draft.mtimeMs - this.epoch);
        assert.equal(this.result.viewport_at_us.length, rows.length);
        assert.equal(this.result.frame_at_us.length, frames.length);
        return this.result;
    }

    close() {
        clearTimeout(this.timer);
        clearInterval(this.interval);
        this.watcher?.close();
        this.start = undefined;
    }
}
