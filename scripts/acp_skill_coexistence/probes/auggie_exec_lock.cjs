const assert = require('node:assert/strict');
const {Worker} = require('node:worker_threads');
const {once} = require('node:events');
const readline = require('node:readline');
const mode = process.argv.at(-1);
assert.ok(['baseline','locked'].includes(mode));
const guard = require('/app/package/native/exec-lock.node');
const workers=[];
const line=readline.createInterface({input:process.stdin})[Symbol.asyncIterator]();
const emit=value=>process.stdout.write(JSON.stringify(value)+'\n');
async function receive(expected) { assert.equal((await line.next()).value, expected); }
async function worker() {
 const worker=new Worker("const {parentPort}=require('node:worker_threads');parentPort.on('message',x=>parentPort.postMessage('alive:'+x));parentPort.postMessage('ready');", {eval:true});
 workers.push(worker);assert.equal((await once(worker,'message'))[0],'ready');return worker;
}
(async()=>{
 emit({phase:'before_worker',mode,node:process.version,arch:process.arch,pid:process.pid});
 await receive('worker');const first=await worker();emit({phase:'before_lock',worker:first.threadId});
 if(mode==='locked') {
  await receive('lock');assert.equal(guard.lock(),0);
  const reply=once(first,'message');first.postMessage('after-lock');assert.equal((await reply)[0],'alive:after-lock');
  const second=await worker();emit({phase:'locked',lock_return:0,existing_worker_alive:true,new_worker_alive:true,worker:second.threadId});
 }
 await receive('exec');emit({phase:'exec_attempt'});
 process.execve('/app/entry',['/app/entry','--inhibit-cache','--library-path','/app/libraries','/app/package/node','-e',"console.log(JSON.stringify({phase:'exec_replaced'}))"],{});
})().catch(async error=>{emit({phase:'probe_failure',code:error.code,message:error.message});await Promise.all(workers.map(w=>w.terminate()));process.exit(2);});
