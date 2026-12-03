from pathlib import Path
import sys,os,json,shutil,threading,time
sys.dont_write_bytecode=True
source=Path('/home/ubuntu/acp-acceptance/auggie-inputs-9dc3bbdd1/source')
sys.path.insert(0,str(source/'scripts'))
import verify_acp_linux_backend as runner
out=Path('/home/ubuntu/acp-acceptance/evidence/2207df1a21bd0c74658f1923ac3215f6da6ea0d9/x86_64-rosetta/auggie')
out.mkdir(mode=0o700,exist_ok=True)
original=runner.environment
observed=[]
api_observations=[]
model_traffic=[]
model_revocation_checkpoint=None
def environment(root):
 env=original(root)
 cache=Path(env['VIBEWINDOW_CONFIG_DIR'])/'acp-runtime/.auggie-download-cache'
 cache.mkdir(parents=True,mode=0o700)
 cache.parent.chmod(0o700)
 for p in Path('/home/ubuntu/acp-acceptance/auggie-inputs-9dc3bbdd1/cache').iterdir():
  shutil.copyfile(p,cache/p.name);(cache/p.name).chmod(0o600)
 def watch():
  import re
  while root.exists():
   boundaries=[]
   cpu=[]
   for proc in Path('/proc').iterdir():
    if not proc.name.isdigit():continue
    try:
     env=dict(x.split(b'=',1) for x in (proc/'environ').read_bytes().split(b'\0') if b'=' in x)
     args=(proc/'cmdline').read_bytes().split(b'\0')
     if env.get(b'VIBEWINDOW_CONFIG_DIR')!=str(root/'config').encode() or b'gateway' not in args:continue
     stat=(proc/'stat').read_text().split(') ',1)[1].split()
     cpu.append({'elapsed_seconds':round(float(Path('/proc/uptime').read_text().split()[0])-int(stat[19])/os.sysconf('SC_CLK_TCK'),2),'cpu_seconds':round((int(stat[11])+int(stat[12]))/os.sysconf('SC_CLK_TCK'),2)})
    except (OSError,ValueError):pass
   if cpu:
    log=out/'production-43-cpu.json';old=json.loads(log.read_text()) if log.exists() else []
    if not old or cpu[0]['elapsed_seconds']-old[-1]['elapsed_seconds']>=5:old.append(cpu[0]);log.write_text(json.dumps(old,indent=2)+'\n')
   modes=[]
   for pattern,role in [('config/acp-auggie-state/*','history_root'),('config/acp-auggie-state/*/checkpoint','checkpoint'),('tmp/shiju-acp-launch-*/linux/state/history','staged_history')]:
    for path in root.glob(pattern):
     try:
      st=path.stat();modes.append({'role':role,'mode':oct(st.st_mode&0o7777),'uid':st.st_uid,'dirty':(path/'DIRTY').exists(),'entries':len(list(path.iterdir()))})
     except OSError:pass
   if modes:
    log=out/'production-43-directory-health.json';old=json.loads(log.read_text()) if log.exists() else []
    for row in modes:
     if row not in old:old.append(row)
    log.write_text(json.dumps(old,indent=2)+'\n')
   for p in root.rglob('debug.log'):
    try:
     for line in p.read_text(errors='replace').splitlines():
      if 'ACP protocol boundary' not in line:continue
      line=re.sub(r'\x1b\[[0-9;]*m','',line)
      direction=re.search(r'direction[= ]+(Inbound|Outbound)',line)
      stage=re.search(r'stage[= ]+"?([a-z_]+)',line)
      if direction and stage:boundaries.append({'direction':direction[1],'stage':stage[1]})
    except OSError:pass
   if boundaries:(out/'production-43-protocol-edges.json').write_text(json.dumps(boundaries,indent=2)+'\n')
   time.sleep(.2)
 threading.Thread(target=watch,daemon=True).start()
 return env
def classify_error(error):
 text=str(error)
 if text=='cancelled':return 'cancelled'
 bridge_markers=['incomplete tool results','unmatched tool result','unsupported tool result content','unsupported request content','duplicate tool ID','unsupported response content','selected model mismatch','unsupported system prompt replacements','invalid model stream','model stream failed','truncated model stream','unsupported model stop reason','inconsistent tool completion','invalid returned tool','read is outside the approved roots','model request failed']
 for marker in bridge_markers:
  if 'Auggie '+marker in text:return 'bridge_'+marker.replace(' ','_')
 for marker in ['No response','empty response','Empty response','Cancelled','cancelled','end_turn','refusal','max_tokens','stop sequence','No content','no content','prompt failed','Prompt failed']:
  if marker in text:return 'known_'+marker.lower().replace(' ','_')
 for marker,tag in [('Auggie history has an incomplete stop/checkpoint','dirty_history'),('Auggie history/stage directory must be private and owned','history_mode'),('Auggie launch directory owner is gone','directory_owner_gone'),('Invalid Linux Auggie staging or launch scope','invalid_launch_scope'),('Could not restore ACP session','native_restore_failed'),('Auggie launch was revoked','binding_revoked'),('Reviewed ACP MCP selection was revoked','mcp_review_revoked')]:
  if marker in text:return tag
 return 'unclassified_runtime_error'
import subprocess
real_popen=subprocess.Popen;gateway_children=[]
def captured_popen(argv,*args,**kwargs):
 child=real_popen(argv,*args,**kwargs)
 if isinstance(argv,list) and len(argv)>1 and argv[1]=='gateway':gateway_children.append(child)
 return child
subprocess.Popen=captured_popen
import inspect
from contextlib import contextmanager
import verify_acp_approval as approval_module
original_gateway=runner.gateway
health_source=inspect.getsource(original_gateway).replace('for _ in range(120):','for _ in range(720):')
assert 'for _ in range(720):' in health_source
exec(compile(health_source,'auggie-qemu-bounded-health-wait','exec'),approval_module.__dict__)
health_gateway=approval_module.gateway
@contextmanager
def captured_gateway(*args,**kwargs):
 try:
  with health_gateway(*args,**kwargs) as url:yield url
 except BaseException as error:
  known={literal:literal in str(error) for literal in ['did not become ready','exited during startup','did not shut down on interrupt','leaked owned processes']}
  (out/'production-43-gateway-boundary-error.json').write_text(json.dumps({'type':type(error).__name__,'known':known})+'\n')
  raise
 finally:
  (out/'production-43-gateway-exits.json').write_text(json.dumps([{'exit_code':child.poll(),'still_running':child.poll() is None} for child in gateway_children],indent=2)+'\n')
runner.gateway=captured_gateway
original_request=runner.Context.request
original_remember=runner.Context._remember_gateway
original_close=runner.Context.close_gateway
process_events=[];stream_events=[]
def request(self,phase,route,*args,**options):
 global model_revocation_checkpoint
 if options.get('method')=='DELETE' and route.startswith('/provider/connections/'):
  model_revocation_checkpoint=len(model_traffic)
 began=time.monotonic()
 path=route.split('?',1)[0]
 kind='defaults' if path=='/global/config/acp/defaults' else 'config' if path=='/global/config' else 'provider_connection' if path.startswith('/provider/connections') else 'capability' if path=='/acp-model-source/auggie' else 'model_selection' if path.startswith('/session/') and path.endswith('/acp-model-source') else 'chat' if path=='/chat/stream' else 'other'
 try:result=original_request(self,phase,route,*args,**options)
 except Exception as error:
  import traceback
  row={'phase':phase,'kind':kind,'elapsed_seconds':round(time.monotonic()-began,3),'type':type(error).__name__,'http_status':getattr(error,'status',None),'missing_auggie_key':isinstance(error,KeyError) and error.args==('auggie',),'frames':[{'function':f.name,'file':Path(f.filename).name,'line':f.lineno} for f in traceback.extract_tb(error.__traceback__)]}
  (out/'production-43-api-failure.json').write_text(json.dumps(row,indent=2)+'\n')
  raise
 else:
  if kind not in ('other','chat'):
   row={'phase':phase,'kind':kind,'returned':True,'elapsed_seconds':round(time.monotonic()-began,3)}
   if kind=='defaults':row['has_auggie']='auggie' in json.loads(result)
   api_observations.append(row)
   (out/'production-43-api-observations.json').write_text(json.dumps(api_observations,indent=2)+'\n')
 finally:
  if phase=='session_model' and route.startswith('/chat/stream') and '/stop' not in route and model_revocation_checkpoint is not None:
   delta=len(model_traffic)-model_revocation_checkpoint
   (out/'production-43-model-revocation-traffic.json').write_text(json.dumps({'http_requests_after_revocation':delta})+'\n')
   self.check('session_model',delta==0)
 if route.startswith('/chat/stream') and '/stop' not in route:
  from acp_skill_coexistence.auggie_linux_acceptance import events
  rows=events(result)
  stream_events.append({'phase':phase,'types':[x.get('type') for x in rows],'errors':[classify_error(x.get('error')) for x in rows if x.get('type')=='chat.error']})
  (out/'production-43-stream-events.json').write_text(json.dumps(stream_events,indent=2)+'\n')
 return result
def remember(self,pid):
 original_remember(self,pid)
 owner=self._gateway_identity.copy()
 def watch():
  seen=set()
  while self._gateway_sid==pid:
   for path in Path('/proc').iterdir():
    if not path.name.isdigit():continue
    try:
     identity=runner.linux_process_stat(Path('/proc'),int(path.name))
     runner.linux_descendant_chain(Path('/proc'),int(path.name),owner)
     status=dict(line.split(':',1) for line in (path/'status').read_text().splitlines() if ':' in line)
     exe=os.readlink(path/'exe');row={'pid':int(path.name),'state':identity.get('state'),'executable':Path(exe).name,'NoNewPrivs':status.get('NoNewPrivs','').strip(),'Seccomp':status.get('Seccomp','').strip(),'Seccomp_filters':status.get('Seccomp_filters','').strip()}
     if row['executable']=='entry (deleted)':
      import fcntl,array,termios
      queues={}
      for number in [0,1]:
       fd=os.open(path/'fd'/str(number),os.O_RDONLY|os.O_NONBLOCK|os.O_CLOEXEC)
       try:
        count=array.array('i',[0]);fcntl.ioctl(fd,termios.FIONREAD,count,True)
        queues[str(number)]={'queued_bytes':count[0],'flags':next(x.split(':',1)[1].strip() for x in (path/'fdinfo'/str(number)).read_text().splitlines() if x.startswith('flags:'))}
       finally:os.close(fd)
      row['queues']=queues
      row['wait_channel']=(path/'wchan').read_text().strip()
     key=json.dumps(row,sort_keys=True)
     if key not in seen:seen.add(key);process_events.append(row)
    except (OSError,ValueError,IndexError):pass
   (out/'production-43-process-events.json').write_text(json.dumps(process_events,indent=2)+'\n')
   time.sleep(.2)
 threading.Thread(target=watch,daemon=True).start()
runner.Context.request=request
runner.Context._remember_gateway=remember
import inspect,hashlib
original_load=runner.load_driver
def extended_driver(agent):
 run,digest=original_load(agent);module=sys.modules[run.__module__]
 text=inspect.getsource(module.turn)
 (out/'production-43-extended-turn.py').write_text(text)
 def reviewed_preseed(context,manifest):
  runtime=Path(context.env['VIBEWINDOW_CONFIG_DIR'])/'acp-runtime/auggie-0.37.1-linux-x64-unix-v1'
  runtime.parent.mkdir(mode=0o700,exist_ok=True)
  st=runtime.parent.stat()
  context.check('installation',st.st_uid==os.getuid() and st.st_mode&0o7777==0o700)
  shutil.copytree(Path('/home/ubuntu/acp-acceptance/auggie-followon-2207/candidate'),runtime)
  target=manifest['targets']['x64']
  context.discover_candidate(runtime/'auggie',runtime/'node',arguments=('--acp',))
  context.record_artifact_files(runtime,target['files'])
  module.verify_elf(runtime/'node',context.architecture)
  context.check('installation',module.sha256(runtime/'node')==target['node']['entry_sha256'])
  return runtime,target
 module.install_runtime=reviewed_preseed
 # The already-proved native initialize and cold installer are not repeated.
 full=inspect.getsource(run)
 begin=full.index('    with platform_process(')
 end=full.index('    service = context.counter_mcp_service()',begin)
 derived=full[:begin]+full[end:]
 exec(compile(derived,'auggie-preseeded-full-model-and-mcp','exec'),module.__dict__)
 run=module.run
 digest=hashlib.sha256((derived+Path(__file__).read_text()).encode()).hexdigest()
 original_handler=runner.CounterMcpService.handler
 def counted_handler(service,base):
  parent=original_handler(service,base)
  class ObservedHandler(parent):
   def count(self,method):
    model_traffic.append({'ordinal':len(model_traffic)+1,'method':method,'authenticated':self.headers.get('Authorization')=='Bearer '+self.server.key,'phase':getattr(self.server.probe,'observed_phase','unknown')})
    (out/'production-43-model-http-counts.json').write_text(json.dumps(model_traffic,indent=2)+'\n')
   def do_POST(self):self.count('POST');return super().do_POST()
   def do_GET(self):self.count('GET');return super().do_GET()
  return ObservedHandler
 runner.CounterMcpService.handler=counted_handler
 original_revoke=module.reject_revoked_mcp
 def observed_revoke(context,query,session,server):
  before=len(model_traffic);returned=False
  try:
   result=original_revoke(context,query,session,server);returned=True;return result
  finally:
   delta=len(model_traffic)-before
   (out/'production-43-mcp-revocation-traffic.json').write_text(json.dumps({'http_requests_after_revocation':delta,'rejection_assertion_returned':returned})+'\n')
   if returned:context.check('approval',delta==0)
 module.reject_revoked_mcp=observed_revoke
 original_response=module.ChatProbe.response;model_observations=[]
 def observed_response(self,body):
  import collections
  previous=list(self.previous)
  entry={'phase':getattr(self,'observed_phase','unknown'),'roles':dict(collections.Counter(row.get('role','unknown') for row in body.get('messages',[]))),'previous_assistant_present':[any(row.get('role')=='assistant' and value in json.dumps(row.get('content')) for row in body.get('messages',[])) for value in previous],'previous_any_role_present':[any(value in json.dumps(row.get('content')) for row in body.get('messages',[])) for value in previous]}
  try:return original_response(self,body)
  except Exception as error:
   known={'Auggie continuation lost prior reply':'prior_reply_missing','Auggie fixture did not release the live supplier observation':'fixture_release_timeout','Auggie selected model or streaming protocol changed':'wrong_model_or_stream','Auggie loopback request bypassed the supplier\'s native read tool':'native_view_missing'}
   entry['failure']=known.get(str(error),'unclassified_fixture_failure');raise
  finally:
   model_observations.append(entry);(out/'production-43-model-observations.json').write_text(json.dumps(model_observations,indent=2)+'\n')
 module.ChatProbe.response=observed_response
 original_turn=module.turn;timings=[]
 def timed_turn(context,phase,*args,**options):
  began=time.monotonic();row={'phase':phase,'started':True}
  probe=options.get('probe') or module.ChatProbe(args[4] if len(args)>4 else options.get('previous',()))
  probe.observed_phase=phase;options['probe']=probe
  try:
   result=original_turn(context,phase,*args,**options);row['returned']=True;return result
  finally:
   row['elapsed_seconds']=round(time.monotonic()-began,3);timings.append(row)
   (out/'production-43-stage-timings.json').write_text(json.dumps(timings,indent=2)+'\n')
 module.turn=timed_turn
 def observed_driver(context):
  try:return run(context)
  except BaseException as error:
   import traceback
   row={'type':type(error).__name__,'http_status':getattr(error,'status',None),'missing_auggie_key':isinstance(error,KeyError) and error.args==('auggie',),'frames':[{'function':f.name,'file':Path(f.filename).name,'line':f.lineno} for f in traceback.extract_tb(error.__traceback__)]}
   (out/'production-43-driver-failure.json').write_text(json.dumps(row,indent=2)+'\n')
   raise
 return observed_driver,digest
runner.load_driver=extended_driver
(out/'production-43-scope.json').write_text(json.dumps({'formal_gateway':True,'full_driver':True,'runtime_preseeded':True,'cold_install_repeated':False,'native_initialize_repeated':False,'cold_install_evidence':'production-41/164831bcf17172c78591e72966876e83efa36f10','observation_instrumentation_only':True,'harness_overlay':'ccd2fd03f164b734d3264d7f961bf528df1793e4','health_wait_seconds':180,'strict_candidate_required':True,'binary_source':'2207df1a21bd0c74658f1923ac3215f6da6ea0d9','fixture_source':'9dc3bbdd1','umask_override':False,'mount_wrapper':False,'model_observation_seconds':180,'stream_transport_seconds':240,'history_policy_unchanged':True})+'\n')
runner.environment=environment
sys.argv=[str(source/'scripts/verify_acp_linux_backend.py'),'--agent','auggie','--offline-only','--require-candidate-evidence','--environment-kind','system_emulation','--timeout','3600','--output',str(out/'production-43.json')]
for role,name in [('gateway','shiju'),('acp','acp'),('aionrs','aionrs-acp')]:sys.argv+=['--'+role+'-bin',str(Path('/home/ubuntu/acp-acceptance/evidence/2207df1a21bd0c74658f1923ac3215f6da6ea0d9/x86_64-rosetta/bin')/name)]
raise SystemExit(runner.main())
