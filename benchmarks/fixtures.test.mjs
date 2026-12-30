import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {Fixtures} from './fixtures.mjs';

function setup(t) {
    const root=fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()),'violet-fixtures-'));
    t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
    const prev=process.env.VIOLET_EPHEMERAL_FIXTURES;
    t.after(()=>{
        if (prev===undefined) delete process.env.VIOLET_EPHEMERAL_FIXTURES;
        else process.env.VIOLET_EPHEMERAL_FIXTURES=prev;
    });
    process.env.VIOLET_EPHEMERAL_FIXTURES='1';
    const dir=path.join(root,'case');
    fs.mkdirSync(dir);
    const pathTo=name=>path.join(dir,name);
    const files=new Fixtures(dir);
    const text='\ufeff正文 😊\r\n';
    fs.writeFileSync(pathTo('note.md'),text);
    files.input(pathTo('note.md'),text);
    fs.writeFileSync(pathTo('shot.png'),'pixels');
    files.capture(pathTo('shot.png'));
    return {files,pathTo,text};
}

test('only matching inputs and captures retired after byte-exact save and undo',t=>{
    const {files,pathTo,text}=setup(t);
    fs.writeFileSync(pathTo('results.json'),'{}');
    fs.writeFileSync(pathTo('after.md'),text);
    fs.renameSync(pathTo('after.md'),pathTo('note.md'));
    assert.equal(files.finish(),2);
    assert.deepEqual(fs.readdirSync(pathTo('.')),['results.json']);
    assert.equal(files.finish(),0);
});

test('leave all files on failed verification or when requested',t=>{
    const {files,pathTo}=setup(t);
    fs.appendFileSync(pathTo('shot.png'),'changed');
    process.env.VIOLET_EPHEMERAL_FIXTURES='0';
    assert.equal(files.finish(),0);
    process.env.VIOLET_EPHEMERAL_FIXTURES='1';
    assert.throws(()=>files.finish(),/changed/);
    assert.equal(fs.readdirSync(pathTo('.')).length,2);
});

test('reject links, paths outside the sandbox and replaced screenshots',t=>{
    const {files,pathTo,text}=setup(t);
    fs.writeFileSync(pathTo('../external'),text);
    assert.throws(()=>files.capture(pathTo('../external')),/outside/);
    fs.symlinkSync(pathTo('../external'),pathTo('link'));
    assert.throws(()=>files.capture(pathTo('link')),/outside/);
    fs.linkSync(pathTo('../external'),pathTo('alias'));
    assert.throws(()=>files.input(pathTo('alias'),text),/private/);
    fs.writeFileSync(pathTo('copy.png'),'pixels');
    fs.renameSync(pathTo('copy.png'),pathTo('shot.png'));
    assert.throws(()=>files.finish(),/changed/);
    assert.equal(fs.readFileSync(pathTo('note.md'),'utf8'),text);
});
