"""Operator recovery: copy only Cargo.lock-verified source archives into fresh homes."""
import hashlib,json,os,re,shutil,stat,subprocess,sys,time
from pathlib import Path
ROOT=Path('/home/acceptance/aionrs-preflight/9ffed48cc')
ASSETS=ROOT/'recipe/patches/acp-model-source/aionrs'
LOCKS={
 'prepared/engine/source/aionrs-8e61a90329fa9f67c4fdf7e97fe02c24dba33f75/Cargo.lock':'a052bb210b7ba03f5e44fedf7bf554444ffa8262efa19d472594a6cc16a64775',
 'prepared/graph/rustcodegraph-8c12a80fde2959486b97d8139f2abb5010a99935/Cargo.lock':'42dd9850d5c0dffec04a8a1a0bed60bc54c0bb4cdb151748be2ad92d3a65cffc'}
def digest(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  for b in iter(lambda:f.read(65536),b''):h.update(b)
 return h.hexdigest()
def entries():
 result={}
 for name,pin in LOCKS.items():
  path=ROOT/name
  if digest(path)!=pin:raise ValueError('Pinned source lock changed')
  for block in path.read_text().split('[[package]]')[1:]:
   values=dict(re.findall(r'^(name|version|source|checksum) = "([^"]+)"$',block,re.M))
   if not values.get('source','').startswith('registry+'):continue
   if values['source']!='registry+https://github.com/rust-lang/crates.io-index':raise ValueError('Other registry')
   filename=values['name']+'-'+values['version']+'.crate';pin=values['checksum']
   if not re.fullmatch(r'[A-Za-z0-9_.+\-]+\.crate',filename) or not re.fullmatch('[0-9a-f]{64}',pin):raise ValueError('Invalid lock entry')
   if filename in result and result[filename]!=pin:raise ValueError('Conflicting archive')
   result[filename]=pin
 if len(result)!=465:raise ValueError('Incomplete locked source input set')
 return result
if len(sys.argv)!=5:raise SystemExit('second-cached.py [--worker|--run|--prepare] BRIDGE EXPECTED_SHA NEW_OUTPUT')
mode,bridge,pin,output=sys.argv[1],Path(sys.argv[2]),sys.argv[3],Path(sys.argv[4])
os.umask(0o077)
if not bridge.is_absolute() or bridge.resolve(strict=True)!=bridge or digest(bridge)!=pin:raise ValueError('Bridge identity mismatch')
if not output.is_absolute() or output.exists():raise ValueError('Fresh absolute output required')
if mode=='--run':
 sys.path.insert(0,str(ROOT/'recipe/scripts'));import cargo_slot
 raise SystemExit(cargo_slot.run(['/usr/bin/python3','-I',str(Path(__file__).resolve()),'--worker',str(bridge),pin,str(output)],root=Path('/work'),number=1))
if mode not in ('--worker','--prepare'):raise ValueError('Unknown mode')
inputs=entries();readonly=ROOT/'verified-readonly-crates'
readonly.mkdir(mode=0o700,exist_ok=True)
for name,pin in inputs.items():
 source=ROOT/'inputs/crates'/name;meta=source.lstat()
 if not stat.S_ISREG(meta.st_mode) or meta.st_nlink!=1 or source.resolve(strict=True)!=source or digest(source)!=pin:raise ValueError('Source archive changed')
 target=readonly/name
 if not target.exists():shutil.copyfile(source,target)
 if digest(target)!=pin:raise ValueError('Copied source changed')
 target.chmod(0o400)
readonly.chmod(0o500)
output.mkdir(mode=0o700)
(output/'input-cache-evidence.json').write_text(json.dumps({'source_locks':LOCKS,'archives':inputs,'compiled_outputs_copied':False,'cache_mode':'0500/0400','private_home_and_target':'created independently by original toolchain helper'},indent=2)+'\n')
if mode=='--prepare':
 print('465 locked archives verified; no Cargo or Rust executed',flush=True);raise SystemExit(0)
sys.path.insert(0,str(ASSETS));import build_linux_common as common
original=common.toolchain;homes=[]
def seeded(target,private):
 cargo,env,compiler=original(target,private)
 cache=Path(env['CARGO_HOME'])/'registry/cache/index.crates.io-1949cf8c6b5b557f';cache.mkdir(mode=0o700,parents=True)
 for name,pin in inputs.items():
  source=readonly/name
  if digest(source)!=pin:raise ValueError('Read-only archive changed')
  destination=cache/name;shutil.copyfile(source,destination)
  if digest(destination)!=pin:raise ValueError('Fresh cache changed')
  destination.chmod(0o400)
 homes.append({'cargo_home':env['CARGO_HOME'],'target':env['CARGO_TARGET_DIR'],'archives_reverified':len(inputs)})
 return cargo,env,compiler
common.toolchain=seeded
import install_linux
start=time.monotonic();code=0
try:
 install_linux.install(output,bridge,install_linux.manifest())
except BaseException:
 code=1;raise
finally:
 (output/'result.json').write_text(json.dumps({'exit_code':code,'elapsed_seconds':round(time.monotonic()-start,3),'fresh_builds':homes},indent=2)+'\n')
