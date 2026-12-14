"""Generate deterministic anonymous encrypted DEFLATE workload without source files.

Only the size distribution, method and coarse content classes are modeled.
The fixed fixture token is public. Never reuse it on real archives.
"""
import argparse
import os
from pathlib import Path
from random import Random
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DEST = ROOT / 'target' / 'benchmark-fixtures'
SIZES = [82069372,337864,1431473017,824323,535851,287028820,558660,
         107903,1928905119,725194,350597463,697482,97873]


def build(name,divisor):
    dest=DEST/(name+'.zip')
    if dest.exists():raise FileExistsError(dest)
    rng=Random(420)
    with tempfile.TemporaryDirectory(dir=DEST) as temp:
        root=Path(temp)/'generated'
        for i,full in enumerate(SIZES):
            new=root / ('' if i<2 else 'set-a' if i<8 else 'set-b')
            new.mkdir(parents=True,exist_ok=True)
            parts=full//divisor
            with (new/f'item-{i:02d}.bin').open('xb') as f:
                while parts:
                    n=min(parts,64<<10)
                    match=int(n*(0.066 if full>1_000_000 else 0.66))
                    f.write(rng.randbytes(n-match))
                    f.write(bytes(match))
                    parts-=n
        exe=Path(os.environ['ProgramFiles'])/'7-Zip/7z.exe'
        p=subprocess.run([exe,'a','-tzip','-mm=Deflate','-mx=1','-mem=ZipCrypto','-p',
                          '-mmt=2','-bd',dest,root.name],cwd=temp,
                         input=b'rove-fixture\nrove-fixture\n',capture_output=True)
        if p.returncode:raise RuntimeError(f"7-Zip failed with {p.returncode}")
    with zipfile.ZipFile(dest) as z:
        files=[x for x in z.infolist() if not x.is_dir()]
        assert len(files)==len(SIZES) and all(x.compress_type==8 and x.flag_bits&1 for x in files)
        assert sum(e.file_size for e in files)==sum(x//divisor for x in SIZES)
        with z.open(files[0],pwd=b'rove-fixture') as f:f.read(8192)
        print(dest, dest.stat().st_size,len(files),flush=True)


if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--full', action='store_true')
    opts=p.parse_args()
    DEST.mkdir(parents=True,exist_ok=True)
    if opts.full:build("full",1)
    else:build("quick",16)
