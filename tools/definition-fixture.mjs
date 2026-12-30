// Local language service fixture. It has no access to the editor's buffer
// except for the explicit didOpen notification in this test.
import assert from 'node:assert/strict';
import {pathToFileURL} from 'node:url';
import path from 'node:path';
const send=o=>{
    const bytes=Buffer.from(JSON.stringify({jsonrpc:'2.0',...o}));
    process.stdout.write("Content-Length: "+bytes.length+'\r\n\r\n');
    process.stdout.write(bytes);
};
let opened=false, answered=false;
function packet({id,method,params}) {
    if(method==='initialize'){
        assert.deepEqual(params.capabilities.general.positionEncodings,['utf-16']);
        send({id,result:{capabilities:{definitionProvider:true}}});
    }else if(method==='textDocument/didOpen'){
        assert(params.textDocument.text.includes('unsaved'));
        opened=true;
    }else if(method==='textDocument/definition'){
        assert(opened);
        assert.deepEqual(params.position,{line:0,character:3});
        send({id:91,method:'workspace/applyEdit',params:{edit:{}}});
        send({id,result:[{targetUri:pathToFileURL(path.resolve('名 target.py')).href,targetSelectionRange:{start:{line:0,character:4},end:{line:0,character:7}}}]});
    }else if(id===91){answered=true;}
    else if(method==='shutdown'){assert(answered);send({id,result:null});}
    else if(method==='exit'){process.exit(0);}
}
let pending=Buffer.alloc(0);
process.stdin.on('data',data=>{
    pending=Buffer.concat([pending,data]);
    for(;;){
        const end=pending.indexOf('\r\n\r\n');
        if(end<0)return;
        const len=Number(/Content-Length:\s*(\d+)/i.exec(pending.subarray(0,end).toString())[1]);
        if(pending.length<end+4+len)return;
        packet(JSON.parse(pending.subarray(end+4,end+4+len)));
        pending=pending.subarray(end+4+len);
    }
});
