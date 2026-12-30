import assert from 'node:assert/strict';
import test from 'node:test';
import {pressure, timing} from './cache-pressure.mjs';

test('only post-key viewport callbacks contribute to each visit',()=>{
    const result=timing([900n, 8000n, 12345n], 1100n);
    assert.deepEqual(result, {first_us:6.9,last_observed_us:11.245,callbacks:2});
});

test('earlier paints cannot be substituted for a missing response',()=>{
    assert.throws(()=>timing([10n,30n],31n),/No document viewport/);
});

test('no standalone session can enable the pressure controls',()=>{
    assert.throws(()=>pressure(null, null, 100),assert.AssertionError);
    assert.throws(()=>pressure(null, {DISPLAY:':0'}, 100),assert.AssertionError);
});
