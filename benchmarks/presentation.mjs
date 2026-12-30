// Convert protocol timestamps only when the compositor's clock is known.
import {execFileSync} from 'node:child_process';
export function clockOffset(){
    return BigInt(execFileSync('python3',['-B','-c',
        'import time; a=time.monotonic_ns(); b=time.clock_gettime_ns(time.CLOCK_MONOTONIC_RAW); c=time.monotonic_ns(); print((a+c)//2-b)'],
        {encoding:'utf8'}).trim());
}
export function feedback(logs,startNs,rawOffset){
    const clock=Number(/violet-present clock=(\d+)/.exec(logs)?.[1]??-1);
    const drops=[...logs.matchAll(/violet-present discarded(?: frame=(\d+))?/g)];
    const shown=[...logs.matchAll(/violet-present timestamp=(\d+) refresh=(\d+)(?: frame=(\d+))?/g)];
    const row={feedback_clock:clock,discarded:drops.length>0,
        discarded_frames:drops.map(m=>Number(m[1]??1)),presented_count:shown.length};
    if(!shown.length||![1,4].includes(clock))return row;
    // Feedback from earlier swaps can still be in flight. Use the earliest
    // confirmed presentation, regardless of event delivery order.
    const first=shown.reduce((a,b)=>BigInt(a[1])<=BigInt(b[1])?a:b);
    const correction=clock===4?rawOffset:0n;
    row.presentation_ms=Number(BigInt(first[1])+correction-startNs)/1e6;
    row.refresh_ms=Number(first[2])/1e6;
    row.presented_frame=Number(first[3]??1);
    return row;
}
