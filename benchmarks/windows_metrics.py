"""Windows process-tree measurements via OS counters. Python 3.13+ (x64).

The tested program starts suspended and is attached to a job before any code
runs. The stopwatch includes process creation and stops after the last process
exits. The monitor runs outside the measured tree for all programs.
"""
import ctypes as c
from ctypes import wintypes as w
import msvcrt
import os
from pathlib import Path
import subprocess
import time
import tempfile

K = c.WinDLL('kernel32',use_last_error=True)
PDH = c.WinDLL('pdh',use_last_error=True)
U32, U64, S64, PTR, HANDLE = c.c_uint32,c.c_uint64,c.c_int64,c.c_void_p,w.HANDLE
if c.sizeof(PTR)!=8:
    raise RuntimeError("Use 64-bit Python")

def fn(dll,name,ret,*args):
    func=getattr(dll,name)
    func.argtypes=args
    func.restype=ret
    return func

class Startup(c.Structure):
    _fields_ = [('cb',U32),('reserved',PTR),('desktop',PTR),('title',PTR),
        ('dims',U32*7),('flags',U32),('show',w.WORD),('cbres',w.WORD),
        ('reserved2',PTR),('stdin',HANDLE),('stdout',HANDLE),('stderr',HANDLE)]

class Process(c.Structure):
    _fields_ = [('process',HANDLE),('thread',HANDLE),('pid',U32),('tid',U32)]

class IO(c.Structure):
    _fields_=[(k,U64) for k in ['read_ops','write_ops','other_ops','read','written','other']]

class JobLimit(c.Structure):
    _fields_=[('process_time',S64),('job_time',S64),('flags',U32),('minws',U64),
        ('maxws',U64),('processes',U32),('affinity',U64),('priority',U32),('sched',U32),
        ('io',IO),('process_limit',U64),('job_limit',U64),('process_peak',U64),('peak',U64)]

class JobStats(c.Structure):
    _fields_=[('user',S64),('kernel',S64),('perioduser',S64),('periodkernel',S64),
        ('faults',U32),('processes',U32),('active',U32),('terminated',U32),('io',IO)]

class Pids(c.Structure):
    _fields_=[('active',U32),('count',U32),('ids',U64*128)]

class Memory(c.Structure):
    _fields_=[('cb',U32),('faults',U32)]+[(name,U64) for name in
        ['peak_ws','ws','peak_pg','pg','peak_np','np','page','peak_page','private']]

class RawCounter(c.Structure):
    _fields_=[('status',U32),('timestamp',w.FILETIME),('first',S64),('second',S64),('count',U32)]

assert c.sizeof(Startup)==104 and c.sizeof(JobLimit)==144 and c.sizeof(JobStats)==96
new_job=fn(K,'CreateJobObjectW',HANDLE,PTR,PTR)
set_job=fn(K,'SetInformationJobObject',w.BOOL,HANDLE,c.c_int,PTR,U32)
query=fn(K,'QueryInformationJobObject',w.BOOL,HANDLE,c.c_int,PTR,U32,PTR)
create=fn(K,'CreateProcessW',w.BOOL,w.LPCWSTR,w.LPWSTR,PTR,PTR,w.BOOL,U32,PTR,w.LPCWSTR,PTR,PTR)
assign=fn(K,'AssignProcessToJobObject',w.BOOL,HANDLE,HANDLE)
resume=fn(K,'ResumeThread',U32,HANDLE)
meminfo=fn(K,'K32GetProcessMemoryInfo',w.BOOL,HANDLE,PTR,U32)
open_proc=fn(K,'OpenProcess',HANDLE,U32,w.BOOL,U32)
close=fn(K,'CloseHandle',w.BOOL,HANDLE)
terminate=fn(K,'TerminateProcess',w.BOOL,HANDLE,U32)
wait=fn(K,'WaitForSingleObject',U32,HANDLE,U32)
status=fn(K,'GetExitCodeProcess',w.BOOL,HANDLE,PTR)
copy=fn(K,'CopyFileExW',w.BOOL,w.LPCWSTR,w.LPCWSTR,PTR,PTR,PTR,U32)
popen=fn(PDH,'PdhOpenQueryW',U32,PTR,U64,PTR)
padd=fn(PDH,'PdhAddEnglishCounterW',U32,HANDLE,w.LPCWSTR,U64,PTR)
pcollect=fn(PDH,'PdhCollectQueryData',U32,HANDLE)
pvalue=fn(PDH,'PdhGetRawCounterValue',U32,HANDLE,PTR,PTR)
pclose=fn(PDH,'PdhCloseQuery',U32,HANDLE)

def checked(ok):
    if not ok:
        raise c.WinError(c.get_last_error())

def uncached_copy(src,dest):
    """Request unbuffered copy and fail if the destination exists."""
    checked(copy(str(src),str(dest),None,None,None,0x1001))

class Volume:
    """Volume-wide throughput, includes other processes and OS writeback."""
    def __init__(self,drive):
        self.q=HANDLE()
        self.counters=[]
        if popen(None,0,c.byref(self.q))!=0:return
        for direction in ('Read','Write'):
            handle=HANDLE()
            if padd(self.q,fr'\LogicalDisk({drive})\Disk {direction} Bytes/sec',0,c.byref(handle))!=0:
                self.counters.clear()
                return
            self.counters.append(handle)

    def sample(self):
        if not self.counters or pcollect(self.q)!=0:return None
        data=[]
        for handle in self.counters:
            raw=RawCounter()
            if pvalue(handle,None,c.byref(raw)) or raw.status>1:return None
            data.append(raw.first)
        return data

    def close(self):
        if self.q:pclose(self.q)

def measure(args,env,stdin_bytes,cwd,timeout=300):
    """Run directly with an in-memory environment and private pipe."""
    job=new_job(None,None)
    checked(job)
    limits=JobLimit()
    limits.flags=0x2000 # Only KILL_ON_JOB_CLOSE. No memory or CPU constraint.
    checked(set_job(job,9,c.byref(limits),c.sizeof(limits)))
    proc=Process()
    count=0
    stats=JobStats()
    ids=Pids()
    peak_ws=private=sample_ws=missed=0
    cpu_peak=0
    si=Startup()
    si.cb=c.sizeof(si)
    si.flags=0x100 # STARTF_USESTDHANDLES
    volume=Volume(Path(cwd).drive)
    read_fd,write_fd=os.pipe()
    capture=tempfile.TemporaryFile('w+b',dir=cwd) if os.environ.get('ROVE_FIXTURE_DEBUG')=='1' else None
    null=os.open(os.devnull,os.O_WRONLY) if capture is None else os.dup(capture.fileno())
    try:
        os.set_inheritable(read_fd,True)
        os.set_inheritable(null,True)
        si.stdin=msvcrt.get_osfhandle(read_fd)
        si.stdout=si.stderr=msvcrt.get_osfhandle(null)
        if stdin_bytes:
            if len(stdin_bytes)>4096:raise ValueError("Private pipe limit")
            os.write(write_fd,stdin_bytes)
        os.close(write_fd)
        write_fd=None
        environment=c.create_unicode_buffer('\0'.join(k+'='+v for k,v in sorted(env.items(),key=lambda kv:kv[0].upper()))+'\0')
        cmd=c.create_unicode_buffer(subprocess.list2cmdline(list(map(str,args))))
        before=volume.sample()
        start=last=time.perf_counter()
        last_cpu=0
        checked(create(str(args[0]),cmd,None,None,True,0x08000404,environment,str(cwd),c.byref(si),c.byref(proc)))
        if not assign(job,proc.process):
            code=c.get_last_error()
            terminate(proc.process,1)
            raise c.WinError(code)
        checked(resume(proc.thread)!=0xffffffff)
        while True:
            checked(query(job,8,c.byref(stats),c.sizeof(stats),None))
            now=time.perf_counter()
            if now-start>timeout:raise TimeoutError("Extraction timed out")
            total=(stats.user+stats.kernel)*1e-7
            if now-last>=0.100:
                cpu_peak=max(cpu_peak,(total-last_cpu)/(now-last))
                last,last_cpu=now,total
            if not stats.active:break
            if stats.processes==1:
                handles=[proc.process]
            else:
                checked(query(job,3,c.byref(ids),c.sizeof(ids),None))
                handles=[proc.process if pid==proc.pid else open_proc(0x0410,False,pid)
                         for pid in ids.ids[:ids.count]]
            current=priv=0
            for h in handles:
                sample=Memory()
                sample.cb=c.sizeof(sample)
                if h and meminfo(h,c.byref(sample),sample.cb):
                    peak_ws=max(peak_ws,sample.peak_ws)
                    current+=sample.ws
                    priv+=sample.private
                else:
                    missed+=1
                if h and h!=proc.process:close(h)
            sample_ws=max(sample_ws,current)
            private=max(private,priv)
            count+=1
            if wait(proc.process,10)==0 and stats.active>1:time.sleep(.005)
        elapsed=now-start
        after=volume.sample()
        checked(query(job,9,c.byref(limits),c.sizeof(limits),None))
        code=U32()
        checked(status(proc.process,c.byref(code)))
        ncpu=os.cpu_count() or 1
        out=dict(seconds=round(elapsed,6),exitCode=code.value,processes=stats.processes,
            peakWorkingSet=peak_ws if stats.processes==1 else max(sample_ws,peak_ws),
            peakPrivateCommit=limits.peak,peakPrivateSampled=private,
            cpuSeconds=round(total,6),avgCpuPct=round(100*total/elapsed/ncpu,3),
            peakCpuPct=round(100*cpu_peak/ncpu,3) if last!=start else None,
            logicalReadBytes=stats.io.read,logicalWriteBytes=stats.io.written,
            logicalReadMBps=round(stats.io.read/elapsed/1e6,2),
            logicalWriteMBps=round(stats.io.written/elapsed/1e6,2),
            samples=count,missedSamples=missed)
        for i,kind in enumerate(('Read','Write')):
            delta=after[i]-before[i] if before and after else None
            out['volume'+kind+'Bytes']=delta
            out['volume'+kind+'MBps']=round(delta/elapsed/1e6,2) if delta is not None else None
        if code.value and capture is not None:
            capture.seek(0)
            print(capture.read().decode('utf8','replace')[-420:])
        return out
    finally:
        for h in (proc.thread,proc.process,job):
            if h:close(h)
        for f in (read_fd,write_fd,null):
            if f is not None:os.close(f)
        if capture is not None:capture.close()
        volume.close()

