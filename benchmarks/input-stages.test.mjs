import test from 'node:test';
import assert from 'node:assert/strict';
import {dispatchUs,phases,traceUs} from './input-stages.mjs';

test('only dispatched presses become times, with no protocol payload retained',()=>{
    assert.equal(dispatchUs('[   1234.567] {Default Queue} wl_keyboard#14.key(1, 2, 3, 1)'),1234567);
    assert.equal(dispatchUs('[  111.123][rs] <- wl_keyboard@4.key, (21, 5, 10, 1)'),111123);
    assert.equal(dispatchUs('[   1234.567] wl_keyboard#14.key(1, 2, 3, 0)'),null);
    assert.equal(dispatchUs('[   1234.567] wl_keyboard#14.keymap(1, 2, 3, 1)'),null);
    assert.equal(dispatchUs('[   1234.567] wl_pointer#14.button(1, 2, 3, 1)'),null);
    assert.equal(traceUs('1970-01-01T00:00:01.234567Z INFO'),1234567);
});

test('unwrap the microsecond counter and reject ambiguous or missing presses',()=>{
    const start=[1_000_000_000n], wall=[(2n**32n-50n)*1000n];
    const t=phases(start,wall,[100],[300],[950],[1025]);
    assert.equal(t.clock,'wall');
    assert.deepEqual(t.entries,[[150,550,300,25]]);
    const u=phases(start,wall,[1_000_150],[300],[950],[1025]);
    assert.equal(u.clock,'monotonic');
    assert.deepEqual(u.entries,t.entries);
    assert.throws(()=>phases(start,wall,[],[],[],[]),/Dispatched/);
    assert.throws(()=>phases(start,start,[1_000_150],[1],[2],[4]),/ambiguous/);
    assert.throws(()=>phases(start,wall,[110],[300],[100],[117]),/Unordered/);
    assert.deepEqual(phases(start,wall,[100],[null],[null],[null]).entries,
        [[150,null,null,null]]);
});
