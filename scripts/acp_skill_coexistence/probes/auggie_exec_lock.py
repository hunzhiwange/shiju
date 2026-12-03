"""Prove TSYNC applies to existing Node workers and denies a baseline-valid exec."""
from pathlib import Path
import argparse,os,sys,subprocess,tempfile,threading,queue,json,time,hashlib,resource,platform
parser=argparse.ArgumentParser(description='Independent reviewed Node execution-lock probe; not gateway acceptance')
parser.add_argument('--candidate',type=Path,required=True)
parser.add_argument('--launcher',type=Path,required=True)
parser.add_argument('--output',type=Path,required=True)
parser.add_argument('--bwrap-wrapper',type=Path)
args=parser.parse_args()
source=Path(__file__).resolve().parents[3]
sys.path.insert(0,str(source/'scripts'))
from verify_acp_linux_backend import linux_process_stat,linux_descendant_chain,linux_isolation,linux_executable_mapping
resource.setrlimit(resource.RLIMIT_CORE,(0,0))
root=args.output.resolve().parent;candidate=args.candidate.resolve()
architecture=platform.machine();assert architecture in ('aarch64','x86_64')
assert os.getuid()!=0 and os.geteuid()!=0
loader='ld-linux-aarch64.so.1' if architecture=='aarch64' else 'ld-linux-x86-64.so.2'
manifest=json.loads((source/'patches/acp-model-source/auggie/linux-runtime.json').read_text())['targets']['arm64' if architecture=='aarch64' else 'x64']['files']
for name in ['package/node','package/native/exec-lock.node',*('libraries/'+x.name for x in (candidate/'libraries').iterdir())]:
 assert hashlib.sha256((candidate/name).read_bytes()).hexdigest()==manifest[name]['sha256']
proc=Path('/proc'); results=[]
def stats(pid):
 output={}
 for t in (proc/str(pid)/'task').iterdir():
  try:
   fields=dict(line.split(':',1) for line in (t/'status').read_text().splitlines() if ':' in line)
   output[int(t.name)]={key:int(fields[key].strip()) for key in ['NoNewPrivs','Seccomp','Seccomp_filters']}
  except FileNotFoundError:pass
 return output
for mode in ['baseline','locked']:
 with tempfile.TemporaryDirectory(prefix='auggie-guard-'+mode+'-') as d:
  stage=Path(d)
  for name in ['workspace','state']:(stage/name).mkdir(mode=0o700)
  log=root/(mode+'.stderr')
  with log.open('w') as error:
   child=subprocess.Popen((["sh",str(args.bwrap_wrapper)] if args.bwrap_wrapper else [])+[str(args.launcher),str(candidate),str(stage),str(Path(__file__).with_suffix('.cjs')),mode],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=error,text=True)
   frames=queue.Queue();seen=[]
   def read():
    for line in child.stdout:
     try:frames.put(json.loads(line))
     except ValueError:frames.put({'invalid_stdout':line.rstrip()})
    frames.put({'eof':True})
   thread=threading.Thread(target=read,daemon=True);thread.start()
   def frame(expected):
    value=frames.get(timeout=25);seen.append(value)
    assert value.get('phase')==expected,(expected,value,log.read_text()[-3000:])
    return value
   def send(command):child.stdin.write(command+'\n');child.stdin.flush()
   try:
    frame('before_worker')
    launchers=[]
    for p in proc.iterdir():
     if not p.name.isdigit():continue
     try:
      if (p/'exe').stat().st_ino==args.launcher.stat().st_ino:launchers.append(int(p.name))
     except (OSError,ValueError):pass
    assert len(launchers)==1,launchers
    owner=linux_process_stat(proc,launchers[0]);node=None
    for p in proc.iterdir():
     if not p.name.isdigit():continue
     try:
      linux_descendant_chain(proc,int(p.name),owner)
      if hashlib.sha256((p/'exe').read_bytes()).hexdigest()==manifest['libraries/'+loader]['sha256']:node=int(p.name);break
     except (OSError,ValueError,IndexError):pass
    assert node is not None
    linux_isolation(proc,node,owner,os.getuid(),filters=1)
    linux_executable_mapping(proc,node,'app/package/node',manifest['package/node']['sha256'])
    linux_executable_mapping(proc,node,'app/package/native/exec-lock.node',manifest['package/native/exec-lock.node']['sha256'])
    before=stats(node);send('worker');frame('before_lock');with_worker=stats(node)
    assert set(with_worker)-set(before),'No existing Node worker thread observed'
    if mode=='locked':
     send('lock');value=frame('locked');assert value['lock_return']==0 and value['existing_worker_alive'] and value['new_worker_alive']
     after=stats(node);survivors=set(with_worker)&set(after)
     assert survivors and (set(with_worker)-set(before))&set(after)
     assert all(after[tid]['Seccomp_filters']>=with_worker[tid]['Seccomp_filters']+1 for tid in survivors)
     assert all(value['NoNewPrivs']==1 and value['Seccomp']==2 for value in after.values())
    else:after=None
    send('exec');frame('exec_attempt')
    code=child.wait(timeout=20);thread.join(timeout=2)
    rest=[]
    while not frames.empty():rest.append(frames.get_nowait())
    seen.extend(rest);stderr=log.read_text()
    if mode=='baseline':assert code==0 and any(row.get('phase')=='exec_replaced' for row in rest),(code,rest,stderr[-3000:])
    else:assert code!=0 and 'process.execve failed with error code EPERM' in stderr and not any(row.get('phase')=='exec_replaced' for row in rest),(code,rest,stderr[-3000:])
    results.append({'mode':mode,'frames':seen,'exit':code,'threads_before':before,'threads_with_worker':with_worker,'threads_after_lock':after,'private_namespaces_verified':['user','net','pid'],'reviewed_node_guard_mapping_verified':True,'execve_denied':mode=='locked'})
   finally:
    if child.poll() is None:child.terminate()
    try:child.wait(timeout=5)
    except subprocess.TimeoutExpired:child.kill();child.wait()
 report={'architecture':architecture,'diagnostic_only':True,'launcher_sha256':hashlib.sha256(args.launcher.read_bytes()).hexdigest(),'launcher_source_sha256':hashlib.sha256(Path(__file__).with_suffix('.rs').read_bytes()).hexdigest(),'node_probe_sha256':hashlib.sha256(Path(__file__).with_suffix('.cjs').read_bytes()).hexdigest(),'temporary_mount_wrapper':bool(args.bwrap_wrapper),'tests':results}
 args.output.write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
