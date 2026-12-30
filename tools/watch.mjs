// Real local folder notifications on a private Xvfb, outside the source tree.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync} from 'node:child_process';
import {setTimeout as wait} from 'node:timers/promises';
import {check, x, key, paste, copy} from './interaction.mjs';

const selected = async () => {
    await key('ctrl+a');
    return copy();
};
await check('origin.txt','initial',async ({id,file,until,log})=>{
    const root = path.dirname(file);
    const stream = path.join(root, 'stream.txt');
    const panel = () => execFileSync('import', ['-window',id,'-crop','200x52+16+108','-depth','8','rgb:-']);
    await key('ctrl+1');
    x('mousemove','--window',id,'500','460');
    await wait(420);
    const original = panel();
    const mark = log().length;
    for(let n=0;n<6;n++) {
        fs.appendFileSync(stream,'event\n');
        await wait(165);
    }
    await wait(310);
    assert(original.equals(panel()), 'Unchanged file list was visually altered');
    const frames = (log().slice(mark).match(/viewport shaped=/g)??[]).length;
    console.log('Inactive file changes, viewport callbacks',frames);
    assert(frames < 6, 'Inactive writes invalidated the viewport for every notification');
    const other = path.join(root,'a-new.txt');
    fs.writeFileSync(other,'a new entry');
    await until(()=>!panel().equals(original));
    await wait(160);
    x('mousemove','--window',id,'90','121','click','1');
    await wait(480);
    assert.equal(await selected(),'a new entry');
    console.log('PASS visible tree gains selectable external entry');
    fs.writeFileSync(other,'external 中 🪶');
    await wait(620);
    assert.equal(await selected(),'external 中 🪶');
    await paste('local unsaved');
    fs.writeFileSync(other,'second external');
    await wait(460);
    await key('ctrl+s');
    await wait(200);
    assert.equal(fs.readFileSync(other,'utf8'),'second external');
    await key('Escape');
    assert.equal(await selected(),'local unsaved');
    assert.equal(fs.readFileSync(file,'utf8'),'initial');
    console.log('PASS clean file reload and conflict preserves disk and local buffer');
},'',true,{'stream.txt':'start\n'});

await check('.tmp-note.txt','first',async ({file})=>{
    const root = path.dirname(file);
    const notes = Array.from({length:640},(_,i)=>path.join(root,'n-'+i+'.txt'));
    for (const name of notes) fs.writeFileSync(name,'fixture');
    fs.writeFileSync(file,'changed during a burst');
    await wait(900);
    assert.equal(await selected(),'changed during a burst');
    for (const name of notes) fs.unlinkSync(name);
    await wait(450);
    fs.writeFileSync(file,'a real dotfile');
    await wait(580);
    assert.equal(await selected(),'a real dotfile');
    await key('F5');
    await wait(350);
    assert.equal(await selected(),'a real dotfile');
    console.log('PASS large notification burst, explicit refresh and visible dotfile updates');
},'',true);
