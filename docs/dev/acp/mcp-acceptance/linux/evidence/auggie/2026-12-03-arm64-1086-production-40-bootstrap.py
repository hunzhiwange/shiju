from pathlib import Path
import sys,os,json,shutil,threading,time
source=Path('/home/xiangmin.guest/acp-acceptance/auggie-source-9dc3bbdd1')
sys.path.insert(0,str(source/'scripts'))
import verify_acp_linux_backend as runner
out=Path('/home/xiangmin.guest/acp-acceptance/evidence/1086d4184bb87e5225e93eed16a1724575e27753/aarch64/auggie')
out.mkdir(mode=0o700,exist_ok=True)
original=runner.environment
observed=[]
model_traffic=[]
model_revocation_checkpoint=None
def environment(root):
 env=original(root)
 cache=Path(env['VIBEWINDOW_CONFIG_DIR'])/'acp-runtime/.auggie-download-cache'
 cache.mkdir(parents=True,mode=0o700)
 cache.parent.chmod(0o700)
 for p in Path('/tmp/shiju-auggie-download-cache-verified').iterdir():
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
    log=out/'production-40-cpu.json';old=json.loads(log.read_text()) if log.exists() else []
    if not old or cpu[0]['elapsed_seconds']-old[-1]['elapsed_seconds']>=5:old.append(cpu[0]);log.write_text(json.dumps(old,indent=2)+'\n')
   modes=[]
   for pattern,role in [('config/acp-auggie-state/*','history_root'),('config/acp-auggie-state/*/checkpoint','checkpoint'),('tmp/shiju-acp-launch-*/linux/state/history','staged_history')]:
    for path in root.glob(pattern):
     try:
      st=path.stat();modes.append({'role':role,'mode':oct(st.st_mode&0o7777),'uid':st.st_uid,'dirty':(path/'DIRTY').exists(),'entries':len(list(path.iterdir()))})
     except OSError:pass
   if modes:
    log=out/'production-40-directory-health.json';old=json.loads(log.read_text()) if log.exists() else []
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
   if boundaries:(out/'production-40-protocol-edges.json').write_text(json.dumps(boundaries,indent=2)+'\n')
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
original_request=runner.Context.request
original_remember=runner.Context._remember_gateway
original_close=runner.Context.close_gateway
process_events=[];stream_events=[]
def request(self,phase,route,*args,**options):
 global model_revocation_checkpoint
 if options.get('method')=='DELETE' and route.startswith('/provider/connections/'):
  model_revocation_checkpoint=len(model_traffic)
 try:result=original_request(self,phase,route,*args,**options)
 finally:
  if phase=='session_model' and route.startswith('/chat/stream') and '/stop' not in route and model_revocation_checkpoint is not None:
   delta=len(model_traffic)-model_revocation_checkpoint
   (out/'production-40-model-revocation-traffic.json').write_text(json.dumps({'http_requests_after_revocation':delta})+'\n')
   self.check('session_model',delta==0)
 if route.startswith('/chat/stream') and '/stop' not in route:
  from acp_skill_coexistence.auggie_linux_acceptance import events
  rows=events(result)
  stream_events.append({'phase':phase,'types':[x.get('type') for x in rows],'errors':[classify_error(x.get('error')) for x in rows if x.get('type')=='chat.error']})
  (out/'production-40-stream-events.json').write_text(json.dumps(stream_events,indent=2)+'\n')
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
   (out/'production-40-process-events.json').write_text(json.dumps(process_events,indent=2)+'\n')
   time.sleep(.2)
 threading.Thread(target=watch,daemon=True).start()
runner.Context.request=request
runner.Context._remember_gateway=remember
import inspect,hashlib
original_load=runner.load_driver
def extended_driver(agent):
 run,digest=original_load(agent);module=sys.modules[run.__module__]
 text=inspect.getsource(module.turn)
 (out/'production-40-extended-turn.py').write_text(text)
 original_handler=runner.CounterMcpService.handler
 def counted_handler(service,base):
  parent=original_handler(service,base)
  class ObservedHandler(parent):
   def count(self,method):
    model_traffic.append({'ordinal':len(model_traffic)+1,'method':method,'authenticated':self.headers.get('Authorization')=='Bearer '+self.server.key,'phase':getattr(self.server.probe,'observed_phase','unknown')})
    (out/'production-40-model-http-counts.json').write_text(json.dumps(model_traffic,indent=2)+'\n')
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
   (out/'production-40-mcp-revocation-traffic.json').write_text(json.dumps({'http_requests_after_revocation':delta,'rejection_assertion_returned':returned})+'\n')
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
   model_observations.append(entry);(out/'production-40-model-observations.json').write_text(json.dumps(model_observations,indent=2)+'\n')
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
   (out/'production-40-stage-timings.json').write_text(json.dumps(timings,indent=2)+'\n')
 module.turn=timed_turn
 return run,digest
runner.load_driver=extended_driver
(out/'production-40-scope.json').write_text(json.dumps({'formal_gateway':True,'full_driver':True,'timing_instrumentation_only':True,'binary_source':'1086d4184bb87e5225e93eed16a1724575e27753','fixture_source':'9dc3bbdd1','umask_override':False,'mount_wrapper':False,'model_observation_seconds':180,'stream_transport_seconds':240,'history_policy_unchanged':True})+'\n')
runner.environment=environment
sys.argv=[str(source/'scripts/verify_acp_linux_backend.py'),'--agent','auggie','--offline-only','--environment-kind','native_host','--timeout','1800','--output',str(out/'production-40.json')]
for role,name in [('gateway','shiju'),('acp','acp'),('aionrs','aionrs-acp')]:sys.argv+=['--'+role+'-bin',str(out.parent/'bin'/name)]
raise SystemExit(runner.main())
