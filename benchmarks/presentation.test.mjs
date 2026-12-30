// node --test benchmarks/presentation.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import {feedback} from './presentation.mjs';

const clock='violet-present clock=1\n';
const missed='violet-present discarded frame=1\n';
const first='violet-present timestamp=2000000000 refresh=16666667 frame=2\n';
const later='violet-present timestamp=2016666667 refresh=16666667 frame=3\n';
const start=1900000000n;

test('no delivery means no synthetic timestamp',()=>{
    for(const log of ['',clock,clock+missed]){
        const row=feedback(log,start,10000n);
        assert.equal(row.presentation_ms,undefined);
        assert.equal(row.presented_frame,undefined);
        assert.equal(row.presented_count,0);
    }
});

test('discarded commit, followed by a real presentation',()=>{
    const row=feedback(clock+missed+first,start,1000000n);
    assert.equal(row.presentation_ms,100);
    assert.equal(row.presented_frame,2);
    assert.deepEqual(row.discarded_frames,[1]);
    assert.equal(row.presented_count,1);
});

test('out-of-order delivery uses earliest timestamp, not earliest log entry',()=>{
    const row=feedback('violet-present clock=4\n'+missed+later+first,start,-500000n);
    assert.equal(row.presentation_ms,99.5);
    assert.equal(row.presented_frame,2);
    assert.equal(row.presented_count,2);
});

test('unknown timebases cannot be interpreted as CLOCK_MONOTONIC',()=>{
    assert.equal(feedback('violet-present clock=42\n'+first,start,0n).presentation_ms,undefined);
    assert.equal(feedback(first,start,0n).presentation_ms,undefined);
});

test('first-generation captures retain their single attempt number',()=>{
    const row=feedback(clock+'violet-present timestamp=2000000000 refresh=4166668',start,100n);
    assert.equal(row.presented_frame,1);
    assert.equal(row.refresh_ms,4.166668);
});
