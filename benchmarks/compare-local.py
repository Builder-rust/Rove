"""Local Windows benchmark. No password, path or archive bytes are written to a report."""
import argparse
import csv
import getpass
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import platform
import shutil
import stat
import statistics
import subprocess
import tempfile
import time
import zipfile
from windows_metrics import measure,uncached_copy

ROOT = Path(__file__).resolve().parents[1]
WINRAR = Path(os.environ["ProgramFiles"]) / "WinRAR/WinRAR.exe"
CLI = ROOT / "target/release/rove.exe"
GUI = ROOT / "target/release/rove-desktop.exe"
RUNS = ROOT / "target" / "local-comparison"


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()


def metadata(archive):
    with zipfile.ZipFile(archive) as z:
        names = set()
        total = 0
        entries=z.infolist()
        for e in entries:
            p = PureWindowsPath(e.filename)
            if (p.is_absolute() or p.root or p.drive or not p.parts or ':' in e.filename
                or any(n == '..' or n.endswith((' ','.')) or os.path.isreserved(n) for n in p.parts)
                or stat.S_IFMT(e.external_attr >> 16) not in [0,stat.S_IFREG,stat.S_IFDIR]
                or e.external_attr & 1024 or p in names):
                raise ValueError('Unsafe input metadata')
            total += e.file_size
            names.add(p)
            # Opening raw data as a plain file is never used. Validate local header
            # names and offsets independently of the two archive applications below.
        if total > 64 << 30 or len(names)>100_000:
            raise ValueError("Oversized data")
        files=[e for e in entries if not e.is_dir()]
        methods=sorted({e.compress_type for e in files})
        return dict(format="ZIP",extension=archive.suffix.lower(),files=len(files),
                    directories=len(entries)-len(files),expandedBytes=total,
                    archiveBytes=archive.stat().st_size,methods=methods,
                    deflateHistoryLimitBytes=32768 if 8 in methods else None,
                    solid=False,encryptedFiles=sum(e.flag_bits&1 for e in files))


def digests(path):
    files=[]
    directories=[]
    for p in sorted(path.rglob("*")):
        if p.is_symlink() or p.is_junction():raise ValueError("Output contains link")
        ident=hashlib.sha256(p.relative_to(path).as_posix().encode('utf8')).hexdigest()
        if p.is_dir():
            directories.append(ident)
        elif p.is_file():
            files.append(dict(pathSha256=ident,bytes=p.stat().st_size,sha256=sha(p)))
        else:raise ValueError("Unexpected output object")
    return dict(files=files,directories=directories)


def extract(binary,mode,archive,dest,pw,threads):
    env=os.environ.copy()
    env.pop('RARINISWITCHES',None)
    pipe=None
    if mode=="WinRAR":
        cmd=[binary,'x','-o-','-y','-inul',archive,str(dest)+'\\']
        if pw:
            if any(c.isspace() or c=='"' for c in pw):
                raise ValueError("WinRAR environment switches cannot safely quote this password")
            env['RARINISWITCHES']='-p'+pw
    else:
        action="--benchmark-extract" if mode=="Desktop" else "extract"
        cmd=[binary,action,archive,dest,'--threads',str(threads)]
        if pw:
            cmd+=['--password-stdin']
            pipe=pw.encode('utf8')+b'\n'
    return measure(cmd,env,pipe,dest.parent)


def summary(rows):
    results=[]
    for tool,cache in sorted({(r['tool'],r['cache']) for r in rows}):
        group=[r for r in rows if r['tool']==tool and r['cache']==cache]
        s=dict(tool=tool,cache=cache,runs=len(group),
               totalSeconds=round(sum(r['seconds'] for r in group),6))
        for key in ('seconds','peakWorkingSet','peakPrivateCommit','extractionMBps','avgCpuPct','peakCpuPct',
                    'logicalReadMBps','logicalWriteMBps','volumeReadMBps','volumeWriteMBps'):
            values=[r[key] for r in group if r[key] is not None]
            s['median'+key[0].upper()+key[1:]]=statistics.median(values) if values else None
        s['maximumWorkingSet']=max(r['peakWorkingSet'] for r in group)
        s['maximumPrivateCommit']=max(r['peakPrivateCommit'] for r in group)
        results.append(s)
    for row in results:
        base=next((s for s in results if s['tool']=='WinRAR' and s['cache']==row['cache']),None)
        if base and row!=base:
            for k in ('medianSeconds','medianPeakWorkingSet','medianPeakPrivateCommit'):
                if base[k]:
                    row[k+'ReductionPct']=round((1-row[k]/base[k])*100,2)
    return results


def main():
    p=argparse.ArgumentParser()
    p.add_argument("archive",type=Path)
    p.add_argument("--fixture",action="store_true",help="Use generated benchmark ZIP, with its public test token")
    p.add_argument("--rounds",type=int,default=6,help="Alternating warm trials per program")
    p.add_argument("--cold",type=int,default=1,help="Additional unbuffered-copy trials per program")
    p.add_argument("--threads",type=int,default=0)
    p.add_argument("--desktop",action="store_true")
    p.add_argument("--cli",type=Path,default=CLI)
    p.add_argument("--gui",type=Path,default=GUI)
    p.add_argument("--no-winrar",action="store_true",help="Rove-only engineering measurements")
    p.add_argument("--keep-first",action="store_true")
    p.add_argument("--inspect-only",action="store_true")
    a=p.parse_args()
    if a.rounds<0 or a.cold<0:raise ValueError("Invalid rounds")
    archive=a.archive.resolve(strict=True)
    info=metadata(archive)
    print(info,flush=True)
    if a.inspect_only:return
    if a.fixture and archive.parent!=(ROOT/"target/benchmark-fixtures").resolve():
        raise ValueError('Generated fixtures only')
    if not a.fixture:
        # Parse all local and central headers with Rove before invoking external
        # tools. No data streams are decoded, no data is extracted.
        subprocess.run([a.cli.resolve(),'list',archive],check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    if archive.drive.casefold()!=ROOT.drive.casefold():raise ValueError("Same volume required")
    pw=""
    if info['encryptedFiles']:
        pw="rove-fixture" if a.fixture else getpass.getpass("Local ZIP password (hidden): ")
        if not pw:raise ValueError("No password")
    RUNS.mkdir(parents=True,exist_ok=True)
    directory=Path(tempfile.mkdtemp(dir=RUNS))
    print("Results",directory,flush=True)
    results=[]
    digest=None
    programs={'WinRAR':WINRAR,'Rove':a.cli.resolve()}
    if a.desktop:programs['Desktop']=a.gui.resolve()
    if a.no_winrar:del programs['WinRAR']
    hashes={tool:sha(binary) for tool,binary in programs.items()}
    winrar_version=None
    if 'WinRAR' in programs:
        winrar_version=subprocess.check_output(['powershell.exe','-NoProfile','-Command',
                    "(Get-Item -LiteralPath \"$env:ProgramFiles\\WinRAR\\WinRAR.exe\").VersionInfo.ProductVersion"],
                    text=True).strip()
    host=dict(platform=platform.platform(),cpu=platform.processor(),logicalCPUs=os.cpu_count(),
              version=winrar_version,programSha256=hashes,archive=info,synthetic=a.fixture,
              inputSha256=sha(archive),passwordInArguments=False,
              launch='direct process, includes startup; no Explorer command involved',
              coldMethod='fresh CopyFileExW COPY_FILE_NO_BUFFERING copy per trial; volume counters show reads',
              warmMethod='complete sequential file read immediately before each trial',
              measurement='Windows job from suspended launch to zero active processes. CPU peaks sampled over >=100ms windows.')
    dump=lambda name,data:(directory/name).write_text(json.dumps(data,indent=2)+'\n',encoding='utf8')
    dump('environment.json',host)
    for condition,n in (('cold-copy',a.cold),('warm',a.rounds)):
        for i in range(n):
            order=list(programs)
            if i%2:order.reverse()
            for tool in order:
                if shutil.disk_usage(directory).free < info['expandedBytes']+info['archiveBytes']+(1<<30):
                    raise RuntimeError("Low disk space")
                binary=programs[tool]
                if sha(binary)!=hashes[tool]:raise RuntimeError("Binary changed during benchmark")
                with tempfile.TemporaryDirectory(dir=directory) as trial:
                    folder=Path(trial)
                    dest=folder/'result'
                    inp=archive
                    if condition=='cold-copy':
                        inp=folder/'copy.zip'
                        uncached_copy(archive,inp)
                    else:
                        with archive.open('rb') as f:
                            buf=bytearray(1024*1024)
                            while f.readinto(buf):pass
                    print(f"Measuring {i+1}/{n} {condition} {tool}",flush=True)
                    r=extract(binary,tool,inp,dest,pw,a.threads)
                    r.update(tool=tool,round=i+1,cache=condition,sequence=len(results)+1,
                             workers='default' if tool=='WinRAR' else a.threads)
                    if r['exitCode']!=0:
                        dump("failure.json",r)
                        raise RuntimeError(f"{tool} exit {r['exitCode']}. Failed trials excluded.")
                    # Every tool pays the same hashing cost outside the timer.
                    manifest=digests(dest)
                    files=manifest['files']
                    total=sum(f['bytes'] for f in files)
                    if (len(files),total)!=(info['files'],info['expandedBytes']):raise RuntimeError("Partial extraction")
                    if digest is None:
                        digest=manifest
                        dump("hashes.json",manifest)
                    if manifest!=digest:raise RuntimeError(f"{tool} hash/structure mismatch")
                    if condition=='cold-copy' and sha(inp)!=host['inputSha256']:raise RuntimeError("Changed input copy")
                    r.update(files=len(files),expandedBytes=total,allHashesMatch=True,
                        extractionMBps=round(total/r['seconds']/1e6,3))
                    print(f"{r['seconds']:.4f} s, {r['peakWorkingSet']/1e6:.2f} MB peak, {r['peakPrivateCommit']/1e6:.2f} MB commit, {r['processes']} processes",flush=True)
                    results.append(r)
                    dump('raw.json',results)
                    dump('summary.json',summary(results))
                    with (directory/'raw.csv').open('w',encoding='utf8',newline='') as f:
                        out=csv.DictWriter(f,fieldnames=list(results[0]))
                        out.writeheader()
                        out.writerows(results)
                    if a.keep_first and len(results)==1:dest.rename(directory/"extracted")
    if sha(archive)!=host['inputSha256']:raise RuntimeError("Archive changed during benchmark")
    for s in summary(results):
        print(s['cache'],s['tool'],s['runs'],s['medianSeconds'],s['medianPeakWorkingSet'])

if __name__=='__main__':main()
