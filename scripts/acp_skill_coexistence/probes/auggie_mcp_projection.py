"""Verify frozen MCP configuration survives upstream settings reload, using the real supplier."""
from pathlib import Path
import os,sys,json,hashlib,tempfile,socketserver,http.server,threading,secrets,time,argparse,platform
source=Path(__file__).resolve().parents[3]
parser=argparse.ArgumentParser(description='Independent supplier MCP projection probe; not gateway acceptance')
parser.add_argument('--candidate',type=Path,required=True)
parser.add_argument('--launcher',type=Path,required=True)
parser.add_argument('--output',type=Path,required=True)
parser.add_argument('--manifest',type=Path,default=source/'patches/acp-model-source/auggie/linux-runtime.json')
args=parser.parse_args()
sys.path.insert(0,str(source/'scripts'))
from verify_acp_integration import Process,text_updates
from verify_acp_linux_backend import linux_process_stat,linux_descendant_chain,linux_isolation,linux_executable_mapping
candidate=args.candidate.resolve();launcher=args.launcher.resolve();architecture=platform.machine();assert architecture in ('aarch64','x86_64')
files=json.loads(args.manifest.read_text())['targets']['arm64' if architecture=='aarch64' else 'x64']['files']
assert len(files)==37
for name,row in files.items():assert hashlib.sha256((candidate/name).read_bytes()).hexdigest()==row['sha256']
reports=[]
for reject in [False,True]:
 with tempfile.TemporaryDirectory(prefix='auggie-settings-native-') as d:
  stage=Path(d)
  for name in ['workspace','state','skills','config']:(stage/name).mkdir(mode=0o700)
  (stage/'state/history').mkdir(mode=0o700)
  token=secrets.token_urlsafe(24);model='deepseek-v4.1-flash-1017'
  server={'type':'http','name':'coexistence','url':'http://127.0.0.1:1/shiju-vtcode-mcp/coexistence','headers':[{'name':'Authorization','value':'Bearer '+token}]}
  config={'endpoint':'http://127.0.0.1:1/','model':model,'token':token,'outputLimit':1024,'mcpServers':[server],'mcpTools':[]}
  for name,value in [('model',config),('session',{'tenantURL':config['endpoint'],'accessToken':token,'scopes':['email']})]:
   path=stage/'config'/(name+'.json');path.write_text(json.dumps(value));path.chmod(0o600)
  state={'model_requests':0,'catalogs':[],'approvals':[],'calls':[],'executions':0,'counter_reads':0,'denials':0};approved={};call_ids={}
  class Handler(http.server.BaseHTTPRequestHandler):
   protocol_version='HTTP/1.1'
   def log_message(self,*args):pass
   def reply(self,status,body):
    data=json.dumps(body).encode();self.send_response(status);self.send_header('Content-Type','application/json');self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
   def do_POST(self):
    if self.headers.get('Authorization')!='Bearer '+token:return self.reply(403,{})
    body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
    if self.path=='/shiju-vtcode-mcp/coexistence':
     method=body.get('method');result={}
     if method=='initialize':result={'protocolVersion':'2025-03-26','capabilities':{'tools':{}},'serverInfo':{'name':'fixture','version':'1'}}
     elif method=='notifications/initialized':return self.reply(202,{})
     elif method=='tools/list':result={'tools':[{'name':name,'inputSchema':{'type':'object','properties':{}}} for name in ['read_probe','execution_count']]}
     elif method=='tools/call':
      name=body['params']['name'];original=body['params'].get('_meta',{}).get('shijuCallId');same_id=original==call_ids.get(name)
      if not same_id or approved.pop(original,None)!=name:state['denials']+=1;return self.reply(403,{})
      state['calls'].append({'name':name,'same_original_id':same_id})
      if name=='read_probe':state['executions']+=1;text='read-effect:1'
      else:state['counter_reads']+=1;text='counter-effect:'+str(state['executions'])
      result={'content':[{'type':'text','text':text}]}
     else:return self.reply(400,{})
     return self.reply(200,{'jsonrpc':'2.0','id':body.get('id'),'result':result})
    assert self.path=='/v1/chat/completions'
    if not state.get('isolation'):
     proc=Path('/proc');owner=linux_process_stat(proc,process.child.pid)
     loader='ld-linux-aarch64.so.1' if architecture=='aarch64' else 'ld-linux-x86-64.so.2'
     found=False
     for path in proc.iterdir():
      if not path.name.isdigit():continue
      try:
       linux_descendant_chain(proc,int(path.name),owner)
       if hashlib.sha256((path/'exe').read_bytes()).hexdigest()!=files['libraries/'+loader]['sha256']:continue
       linux_isolation(proc,int(path.name),owner,os.getuid(),filters=2)
       for name in ['node','native/exec-lock.node']:
        linux_executable_mapping(proc,int(path.name),'app/package/'+name,files['package/'+name]['sha256'])
       found=True;break
      except (OSError,ValueError,IndexError):pass
     assert found
     state['isolation']={'namespaces':['user','net','pid'],'seccomp_filters_minimum':2,'node_guard_mapping_digest_verified':True}
    state['model_requests']+=1;names={r['function']['name'] for r in body.get('tools',[])}
    state['catalogs'].append({'read': 'read_probe_coexistence' in names,'counter':'execution_count_coexistence' in names})
    assert state['catalogs'][-1]=={'read':True,'counter':True}
    tools=[m for m in body['messages'] if m['role']=='tool']
    if not tools:
     name='read_probe';call=secrets.token_hex(16);call_ids[name]=call
     delta={'tool_calls':[{'index':0,'id':call,'type':'function','function':{'name':name+'_coexistence','arguments':'{}'}}]};finish='tool_calls'
    elif len(tools)==1:
     assert tools[0]['tool_call_id']==call_ids['read_probe']
     text=tools[0]['content'];assert ('read-effect:1' in text) if not reject else ('read-effect:' not in text)
     name='execution_count';call=secrets.token_hex(16);call_ids[name]=call
     delta={'tool_calls':[{'index':0,'id':call,'type':'function','function':{'name':name+'_coexistence','arguments':'{}'}}]};finish='tool_calls'
    else:
     assert len(tools)==2 and tools[1]['tool_call_id']==call_ids['execution_count']
     assert 'counter-effect:'+('0' if reject else '1') in tools[1]['content']
     delta={'content':'native-mcp-proof'};finish='stop'
    data=('data: '+json.dumps({'choices':[{'delta':delta,'finish_reason':finish}]})+'\n\ndata: [DONE]\n\n').encode()
    self.send_response(200);self.send_header('Content-Type','text/event-stream');self.send_header('Content-Length',str(len(data)));self.end_headers();self.wfile.write(data)
  class Server(socketserver.ThreadingMixIn,socketserver.UnixStreamServer):daemon_threads=True
  with Server(str(stage/'relay.sock'),Handler) as relay:
   (stage/'relay.sock').chmod(0o600);threading.Thread(target=relay.serve_forever,daemon=True).start()
   process=Process([str(launcher),str(candidate),str(stage),str(Path(__file__).resolve()),'vendor'],stage/'workspace',os.environ.copy(),stage/'private.stderr',own_session=True)
   began=time.monotonic()
   try:
    result,_=process.call('initialize',{'protocolVersion':1,'clientCapabilities':{}});assert result['protocolVersion']==1
    session,_=process.call('session/new',{'cwd':'/tmp/work','mcpServers':[]});sid=session['sessionId']
    def permission(frame):
     if frame.get('method')!='session/request_permission':return
     p=frame['params'];call=p['toolCall']['toolCallId'];title=p['toolCall']['title'];name=next(n for n in call_ids if call_ids[n]==call)
     assert title=='mcp__auggie__'+name+'_coexistence'
     denied=reject and name=='read_probe';kind='reject_once' if denied else 'allow_once'
     choice=next(o['optionId'] for o in p['options'] if o['kind']==kind)
     if not denied:approved[call]=name
     state['approvals'].append({'tool':name,'denied':denied,'same_original_id':True})
     process.child.stdin.write(json.dumps({'jsonrpc':'2.0','id':frame['id'],'result':{'outcome':{'outcome':'selected','optionId':choice}}})+'\n');process.child.stdin.flush()
    result,frames=process.call('session/prompt',{'sessionId':sid,'prompt':[{'type':'text','text':'Read using managed read_probe then verify independent execution_count.'}]},on_frame=permission)
    assert result['stopReason']=='end_turn' and 'native-mcp-proof' in ''.join(text_updates(frames))
    assert state['executions']==(0 if reject else 1) and state['counter_reads']==1
    state['passed']=True
   except Exception as error:
    import traceback
    state['failure_type']=type(error).__name__;state['failure_frames']=[{'function':f.name,'line':f.lineno} for f in traceback.extract_tb(error.__traceback__)]
   finally:process.close()
  state.update(rejected=reject,elapsed_seconds=round(time.monotonic()-began,3),candidate_members_verified=37,diagnostic_only=True,formal_gateway=False,mount_wrapper=False,umask_override=False,architecture=architecture,counter_kind='private_unix_http_fixture',formal_host_approval_ledger=False,launcher_sha256=hashlib.sha256(launcher.read_bytes()).hexdigest(),probe_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest())
  reports.append(state);args.output.write_text(json.dumps(reports,indent=2)+'\n')
print(json.dumps(reports,indent=2))
assert all(row.get('passed') for row in reports)
