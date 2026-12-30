// Timing only for diagnostic clients launched by continuous.mjs in the
// isolated Weston session. Never retain keycodes, text, or a protocol dump.
const rollover=2**32;
const us=value=>Number((value/1000n)%BigInt(rollover));
const since=(later,earlier)=>(later-earlier+rollover)%rollover;

export function dispatchUs(line) {
    const plain=line.replace(/\x1b\[[\d;]*m/g,'');
    // The Rust and system Wayland clients format calls slightly differently.
    if (!/\bwl_keyboard[@#]\d+\.key,?\s*\(.*,\s*(?:Uint\()?1\)?\)\s*$/.test(plain))
        return null;
    const at=plain.match(/\[\s*(\d+)\.(\d{3})\]/);
    return at?(Number(at[1])*1000+Number(at[2]))%rollover:null;
}

export function traceUs(line) {
    const at=line.match(/(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)\.(\d{6,9})Z/);
    if (!at) return null;
    return (Date.parse(at[1]+'Z')*1000+Number(at[2].slice(0,6)))%rollover;
}

export function phases(sent,wall,dispatch,paint,trace,latency) {
    // Each timed sequence contains only individual synthetic presses.
    // Without one timestamp per press it is unsafe to pair by index.
    if (dispatch.length!==sent.length)
        throw Error('Dispatched '+dispatch.length+' of '+sent.length+' synthetic presses');
    let domain;
    const entries=sent.map((start,i)=>{
        // Validate the protocol clock against both clocks of the sender.
        const elapsed=latency[i]??40_000;
        const options=[['wall',since(dispatch[i],us(wall[i]))],
            ['monotonic',since(dispatch[i],us(start))]]
            .filter(([,value])=>value<=Math.max(200_000,elapsed));
        if (options.length!==1) throw Error('Unrecognized or ambiguous protocol clock');
        const [clock,arrival]=options[0];
        domain??=clock;
        if (clock!==domain) throw Error('Protocol clock changed');
        if (latency[i]===null || trace[i]===null) return [arrival,null,null,null];
        const viewport=since(trace[i],us(wall[i]));
        if (viewport>1_000_000 || viewport<arrival || viewport<paint[i])
            throw Error('Unordered event times');
        return [arrival,viewport-arrival-paint[i],paint[i],Math.round(latency[i]-viewport)];
    });
    return {unit:'us',clock:domain,
        columns:['send_to_client','dispatch_and_frame_before_viewport','viewport','trace_to_receiver'],entries};
}
