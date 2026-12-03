"""Ordinary config protocol only: no sandbox/model acceptance and no native CLI."""
from pathlib import Path
import os,sys,json,shutil,tempfile,time,hashlib,traceback
sys.dont_write_bytecode=True
base=Path('/tmp/shiju-auggie-config-probe-164')
source=Path('/work/fixed/164831bcf17172c78591e72966876e83efa36f10/shiju')
bins=Path('/work/build-evidence/164831bcf17172c78591e72966876e83efa36f10/bin')
sys.path.insert(0,str(source/'scripts'))
from verify_acp_approval import environment,gateway,request
identity=json.loads((base/'identity.json').read_text())
for role,name in [('gateway','shiju'),('acp','acp'),('aionrs','aionrs-acp')]:
 assert hashlib.sha256((bins/name).read_bytes()).hexdigest()==identity[role]['sha256']
manifest=json.loads((source/'patches/acp-model-source/auggie/linux-runtime.json').read_text())['targets']['x64']['files']
assert len(manifest)==37
for name,row in manifest.items():assert hashlib.sha256((base/'candidate'/name).read_bytes()).hexdigest()==row['sha256']
report={'ordinary_protocol_only':True,'sandbox_tested':False,'model_tested':False,'native_cli_tested':False,'runtime_preseeded':True,'cold_install_not_repeated':True,'candidate_members_verified':37,'binary_identity':identity,'requests':[]}
phase='setup'
def error_info(error):
 return {'type':type(error).__name__,'http_status':getattr(error,'status',None),'missing_auggie_key':isinstance(error,KeyError) and error.args==('auggie',),'frames':[{'function':f.name,'file':Path(f.filename).name,'line':f.lineno} for f in traceback.extract_tb(error.__traceback__)]}
def persist(): (base/'config42-receipt.json').write_text(json.dumps(report,indent=2)+'\n')
with tempfile.TemporaryDirectory(prefix='auggie-rosetta-config-',dir=base) as d:
 root=Path(d);env=environment(root);workspace=root/'workspace';workspace.mkdir(mode=0o700)
 for key,name in [('XDG_CONFIG_HOME','xdg-config'),('XDG_CACHE_HOME','xdg-cache'),('XDG_DATA_HOME','xdg-data'),('XDG_STATE_HOME','xdg-state'),('XDG_RUNTIME_DIR','xdg-runtime')]:
  p=root/name;p.mkdir(mode=0o700);env[key]=str(p)
 env['RUST_LOG']='warn'
 parent=Path(env['VIBEWINDOW_CONFIG_DIR'])/'acp-runtime';parent.mkdir(mode=0o700)
 runtime=parent/'auggie-0.37.1-linux-x64-unix-v1';shutil.copytree(base/'candidate',runtime)
 for name,row in manifest.items():assert hashlib.sha256((runtime/name).read_bytes()).hexdigest()==row['sha256']
 def call(kind,path,body=None,method=None):
  began=time.monotonic();row={'kind':kind}
  try:
   value=json.loads(request(url,path,body,method,timeout=60));row['returned']=True
   if kind=='defaults':row['has_auggie']=isinstance(value,dict) and 'auggie' in value
   else:row['json_kind']=type(value).__name__
   return value
  except BaseException as error:row['error']=error_info(error);raise
  finally:
   row['elapsed_seconds']=round(time.monotonic()-began,3);report['requests'].append(row);persist()
 try:
  with gateway(str(bins/'shiju'),root,env,cwd=workspace,verify_cleanup=True) as url:
   try:
    phase='read_defaults';values=call('defaults','/global/config/acp/defaults');spec=values['auggie']
    report['default_command_matches_seeded_runtime']=spec['command']==str(runtime/'auggie')
    phase='patch_config'
    call('patch','/global/config',{'workspace_dir':str(workspace),'acp':{'auggie':spec},'agents':{'acp-auggie':{'enabled':True,'runtime':{'kind':'acp','backend':'auggie'},'defaults':{'skills':{'mode':'fixed','value':[]},'mcp':{'mode':'fixed','value':[]}}}},'providers':{'auggie-linux-loopback':{'api':'http://127.0.0.1:1/v1','adapter':'openai-compatible','models':{'deepseek-v4.1-flash-1017':{'status':'active','tool_call':True,'limit':{'context':100000,'output':1024}}}}}},method='PATCH')
    report['protocol_passed']=True
   except BaseException as error:report['first_error']={'phase':phase,**error_info(error)}
 except BaseException as error:report['gateway_or_cleanup_error']=error_info(error)
 report['runtime_members_unchanged']=all((runtime/name).is_file() and hashlib.sha256((runtime/name).read_bytes()).hexdigest()==row['sha256'] for name,row in manifest.items())
 persist()
print(json.dumps(report,indent=2))
