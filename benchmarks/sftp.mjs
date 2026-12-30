// Inject variable response delays. The server stays local.
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
const binary=fileURLToPath(new URL('../target/qa/sftp/usr/lib/openssh/sftp-server',import.meta.url));
const server=spawn(binary,[],{stdio:['pipe','pipe','inherit']});
const short=!!process.env.VIOLET_SHORT_READ;
let number=0;
function frames(stream,receive) {
    let pending=Buffer.alloc(0);
    stream.on('data',chunk=>{
        pending=pending.length ? Buffer.concat([pending,chunk]) : chunk;
        while(pending.length>=4 && pending.length>=pending.readUInt32BE(0)+4) {
            const end=pending.readUInt32BE(0)+4;
            receive(pending.subarray(0,end));pending=pending.subarray(end);
        }
    });
}
frames(process.stdin,packet=>{
    if(short && packet[4]===5 && ++number%7===1) {
        const at=packet.length-4;
        packet.writeUInt32BE(Math.min(12001,packet.readUInt32BE(at)),at);
    }
    server.stdin.write(packet);
});
frames(server.stdout,packet=>{
    // A slower packet at the tail of the old fixed batch exposes the barrier.
    if(packet[4]===103 && !short) {
        setTimeout(()=>process.stdout.write(packet),++number%8===0?16:5);
    }else process.stdout.write(packet);
});
process.stdin.on('end',()=>server.stdin.end());
