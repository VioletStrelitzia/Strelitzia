// Real key events and disk readbacks for buffer-local code editing.
import {check,x,key,copy,paste} from './interaction.mjs';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {setTimeout as wait} from 'node:timers/promises';

const source=fs.readFileSync('docs/code/measure.py','utf8');
await check('measure.py',source,async({id,shot,save})=>{
    x('windowsize',id,'1140','804');
    await key('ctrl+shift+b');
    await key('ctrl+r'); await paste('summarize');
    await shot('symbols');
    await key('Return'); await wait(150);
    await key('Home'); await key('shift+End');
    assert.equal(await copy(),'def summarize(samples: list[Measurement]) -> str:');
    await key('Left');await shot('outline');
    await key('ctrl+slash');
    await save(source.replace('def summarize','# def summarize'));
    await key('ctrl+z');await save(source);
},'theme="dark"\n',true);

const py='def velocity():\r\n    return 42\r\n\r\nvel\r\n';
await check('word.py',py,async ({save,shot})=>{
    await key('ctrl+End');await key('Up');await key('End');
    await key('alt+slash');await shot('complete');await key('Return');
    await save(py.replace('vel\r\n','velocity\r\n'));
    // Under Xvfb xdotool maps the F12 name to Alt+F12 (a duplicate
    // high-level keysym). Send the physical evdev key with no modifier.
    await key('96'); await shot('definition'); await key('Home'); await key('shift+End');
    assert.equal(await copy(),'def velocity():');
    await key('ctrl+z');await save(py);
    await key('ctrl+Home');await key('End');await key('Return');await paste('pass');
    await save(py.replace('():','():\r\n    pass'));
});

await check('pairs.rs','fn demo() ',async({save})=>{
    await key('ctrl+End');await key('braceleft');
    await save('fn demo() {}');
    await key('BackSpace');await save('fn demo() ');
    await key('ctrl+z');await key('Return');await paste('run();');
    await save('fn demo() {\n    run();\n}');
    await key('ctrl+a');await key('Tab');await save('    fn demo() {\n        run();\n    }');
    await key('shift+Tab');await save('fn demo() {\n    run();\n}');
    await key('ctrl+a');await paste('(');await save('(');
    await key('ctrl+z');await save('fn demo() {\n    run();\n}');
});

await check('literal.py','',async({save})=>{
    await key('bracketleft');
    await save('[');
},'auto_pairs=false\n');

await check('text.txt','',async({save})=>{
    await key('bracketleft');
    await save('[');
});

await check('syntax.py','x = 42\n\ndef broken(:\n    pass\n',async({file})=>{
    // Xvfb evdev keycode 74 is F8. Wait for the asynchronous parse.
    await wait(250);await key('74');await key('Home');await key('shift+End');
    assert.equal(await copy(),'def broken(:');
    assert.equal(fs.readFileSync(file,'utf8'),'x = 42\n\ndef broken(:\n    pass\n');
});

await check('matching.rs','fn f() { let x = (12 + 24); }\n',async()=>{
    await key('ctrl+Home');
    for (let i=0;i<4;i++) await key('Right');
    await key('ctrl+m');await key('shift+Right');
    assert.equal(await copy(),')');
});
