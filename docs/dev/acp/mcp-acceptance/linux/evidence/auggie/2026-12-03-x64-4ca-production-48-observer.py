from pathlib import Path
import argparse,json,os,subprocess,time

def identity(pid):
 fields=(Path('/proc')/str(pid)/'stat').read_text().rsplit(')',1)[1].split()
 return {'pid':pid,'ppid':int(fields[1]),'start':int(fields[19])},fields

def snapshot(owner,binaries):
 rows=[]
 for path in Path('/proc').iterdir():
  if not path.name.isdigit():continue
  try:
   pid=int(path.name);item,fields=identity(pid);current=item;seen=set()
   while current['pid']!=owner['pid']:
    if current['pid']<=1 or current['pid'] in seen or len(seen)>64:raise ValueError()
    seen.add(current['pid']);current,_=identity(current['ppid'])
   if identity(owner['pid'])[0]!=owner:continue
   exe=(path/'exe').readlink();name=exe.name
   role='fixture' if pid==owner['pid'] else 'gateway' if str(exe)==str(binaries/'shiju') else 'bwrap' if name=='bwrap' else 'supplier' if name=='entry (deleted)' else None
   if role is None:continue
   row={**item,'role':role,'state':fields[0],'cpu_seconds':round((int(fields[11])+int(fields[12]))/os.sysconf('SC_CLK_TCK'),3)}
   status=dict(line.split(':',1) for line in (path/'status').read_text().splitlines() if ':' in line)
   for key in ['NoNewPrivs','Seccomp','Seccomp_filters']:row[key]=int(status[key].strip()) if key in status else None
   try:row['io']={key:int(value) for key,value in (line.split(':',1) for line in (path/'io').read_text().splitlines()) if key in {'rchar','wchar','syscr','syscw','read_bytes','write_bytes','cancelled_write_bytes'}}
   except OSError:row['io']=None
   row['wait_channel']=(path/'wchan').read_text().strip();rows.append(row)
  except (OSError,ValueError,IndexError):pass
 return rows

def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--binaries',type=Path,required=True);p.add_argument('command',nargs=argparse.REMAINDER);args=p.parse_args()
 command=args.command[1:] if args.command and args.command[0]=='--' else args.command
 if not command:raise ValueError('missing fixture command')
 args.output.parent.mkdir(mode=0o700,exist_ok=True)
 st=args.output.parent.stat();assert st.st_uid==os.getuid() and st.st_mode&0o7777==0o700
 fd=os.open(args.output,os.O_CREAT|os.O_EXCL|os.O_WRONLY|os.O_NOFOLLOW,0o600)
 child=subprocess.Popen(command);owner,_=identity(child.pid);began=time.monotonic();samples=[];known={}
 def save(code=None):
  data=json.dumps({'root_identity':owner,'interval_seconds':2,'read_only_metadata':True,'samples':samples,'fixture_exit':code},indent=2).encode();os.lseek(fd,0,0);os.write(fd,data);os.ftruncate(fd,len(data))
 try:
  while child.poll() is None:
   rows=snapshot(owner,args.binaries.resolve())
   for row in rows:known[row['pid']]={'pid':row['pid'],'ppid':row['ppid'],'start':row['start']}
   samples.append({'elapsed_seconds':round(time.monotonic()-began,3),'processes':rows});save();time.sleep(2)
  code=child.wait();save(code)
  remaining=[]
  for pid,expected in known.items():
   try:
    actual,_=identity(pid)
    if actual==expected:remaining.append(actual)
   except (OSError,ValueError,IndexError):pass
  args.output.with_name('observer-48-release.json').write_text(json.dumps({'remaining_observed_identities':remaining,'fixture_exit':code},indent=2)+'\n')
  return code
 finally:os.close(fd)
if __name__=='__main__':raise SystemExit(main())
