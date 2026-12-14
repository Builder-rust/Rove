"""Compare release Rove with installed WinRAR using a verified Silesia ZIP."""

import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import platform
import random
import shutil
import subprocess
import tempfile
import zipfile

from windows_metrics import measure, uncached_copy


ROOT = Path(__file__).resolve().parents[1]
PROGRAM_FILES = Path(os.environ["ProgramFiles"])
SILESIA_SHA256 = "0626e25f45c0ffb5dc801f13b7c82a3b75743ba07e3a71835a41e3d9f63c77af"
SILESIA_NAMES = "dickens mozilla mr nci ooffice osdb reymont samba sao webster xml x-ray".split()
PASSWORD = "rove-benchmark-fixture"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def manifest(path):
    return {
        p.relative_to(path).as_posix(): (p.stat().st_size, sha256(p)) if p.is_file() else None
        for p in path.rglob("*")
    }


def prepare_inputs(work, silesia_zip):
    if sha256(silesia_zip) != SILESIA_SHA256:
        raise ValueError("Unexpected Silesia ZIP SHA-256")
    silesia = work / "Silesia"
    silesia.mkdir()
    with zipfile.ZipFile(silesia_zip) as archive:
        if sorted(archive.namelist()) != sorted(SILESIA_NAMES):
            raise ValueError("Unexpected Silesia ZIP entries")
        for name in SILESIA_NAMES:
            with archive.open(name) as source, (silesia / name).open("xb") as target:
                shutil.copyfileobj(source, target)

    logs = work / "JSONL"
    logs.mkdir()
    batch = "".join(
        f'{{"device":{i},"region":"eu","value":{i * 23 % 127},"ok":true}}\n'
        for i in range(4096)
    )
    (logs / "readings.jsonl").write_bytes(batch.encode("ascii") * 64)

    tiny = work / "Tiny"
    for group in range(32):
        folder = tiny / f"group-{group:02d}"
        folder.mkdir(parents=True)
        for i in range(64):
            (folder / f"sample-{i:02d}.csv").write_bytes(
                (f"id,group,reading\n{i},{group},42\n" * 16).encode("ascii")
            )

    random_data = work / "Random"
    random_data.mkdir()
    generator = random.Random(196)
    with (random_data / "random.bin").open("xb") as stream:
        for _ in range(64):
            stream.write(generator.randbytes(1 << 20))

    aes = work / "Protected"
    aes.mkdir()
    shutil.copyfile(silesia / "mozilla", aes / "binary-é")
    shutil.copyfile(silesia / "xml", aes / "records-日.xml")
    (aes / "empty").touch()
    (aes / "empty-dir").mkdir()
    return logs, tiny, random_data, silesia, aes


def winrar_version(winrar):
    return subprocess.check_output(
        ["powershell.exe", "-NoProfile", "-Command",
         "(Get-Item -LiteralPath $env:ROVE_BENCH_WINRAR).VersionInfo.ProductVersion"],
        env=dict(os.environ, ROVE_BENCH_WINRAR=str(winrar)), text=True,
    ).strip()


def rotate(items, trial):
    offset = trial % len(items)
    return items[offset:] + items[:offset]


def zip_aes_bits(archive):
    with zipfile.ZipFile(archive) as source:
        strengths = set()
        for entry in source.infolist():
            if entry.is_dir() or not entry.file_size:
                continue
            extra = entry.extra
            while len(extra) >= 4:
                tag = int.from_bytes(extra[:2], "little")
                length = int.from_bytes(extra[2:4], "little")
                if tag == 0x9901 and length == 7 and entry.compress_type == 99:
                    strengths.add({1: 128, 2: 192, 3: 256}[extra[8]])
                    break
                extra = extra[4 + length:]
            else:
                raise ValueError("Nonempty entry lacks a ZIP AES record")
        return sorted(strengths)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("silesia_zip", type=Path)
    parser.add_argument("--rove", type=Path, default=ROOT / "target/release/rove.exe")
    parser.add_argument("--winrar", type=Path, default=PROGRAM_FILES / "WinRAR/WinRAR.exe")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--suite", choices=("main", "read"), default="main")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    winrar = args.winrar.resolve(strict=True)
    output_dir = ROOT / "target" / "qa"
    output_dir.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="winrar-", dir=output_dir))
    print(f"Results: {work}", flush=True)
    rove = work / "rove.exe"
    shutil.copyfile(args.rove, rove)
    logs, tiny, random_data, silesia, protected = prepare_inputs(work, args.silesia_zip)
    inputs = {source.name: manifest(source) for source in (logs, tiny, random_data, silesia, protected)}
    executables = {
        "Rove": {"version": subprocess.check_output([rove, "--version"], text=True).strip(),
                 "sha256": sha256(rove), "bytes": rove.stat().st_size},
        "WinRAR": {"version": winrar_version(winrar), "sha256": sha256(winrar),
                   "bytes": winrar.stat().st_size},
    }
    (work / "metadata.json").write_text(json.dumps(dict(
        platform=platform.platform(), cpu=os.environ.get("PROCESSOR_IDENTIFIER"),
        logicalCpus=os.cpu_count(), runs=args.runs, suite=args.suite, executables=executables,
        silesiaSha256=SILESIA_SHA256, inputs=inputs,
    ), indent=2), encoding="utf-8")

    env = os.environ.copy()
    env.pop("RARINISWITCHES", None)
    winrar_base = ["-cfg-", "-y", "-inul"]
    csv_path = work / "raw.csv"

    def timed(tool, operation, archive, flags=(), path=None, password=False):
        if tool == "Rove":
            command = [rove, operation, archive, *flags]
            if path is not None:
                command.insert(3, path)
            if password:
                command.append("--password-stdin")
        else:
            command = [winrar, {"create": "a", "test": "t", "extract": "x"}[operation],
                       *winrar_base, *flags]
            if password:
                command.append(f"-p{PASSWORD}")  # Public fixture token only.
            command.append(archive)
            if path is not None:
                command.append(str(path) + "\\" if operation == "extract" else path)
        data = (PASSWORD + "\n").encode("ascii") if password and tool == "Rove" else None
        row = measure(command, env, data, work)
        if row["exitCode"] != 0:
            raise RuntimeError(f"{tool} {operation} {archive.name} failed: {row['exitCode']}")
        return row

    def check(source, dest):
        roots = list(dest.iterdir())
        if len(roots) != 1 or roots[0].name != source.name or manifest(roots[0]) != inputs[source.name]:
            raise ValueError(f"Extracted tree differs: {dest}")

    def record(row, scenario, source, tool, operation, trial, archive, profile, producer=None):
        size = sum(entry[0] for entry in inputs[source.name].values() if entry is not None)
        item = dict(scenario=scenario, dataset=source.name, tool=tool, operation=operation,
                    trial=trial, profile=profile, producer=producer or tool,
                    inputBytes=size, archiveBytes=archive.stat().st_size,
                    throughputMiBps=round(size / (1 << 20) / row["seconds"], 3), **row)
        with csv_path.open("a", newline="", encoding="utf-8") as target:
            writer = csv.DictWriter(target, fieldnames=list(item))
            if target.tell() == 0:
                writer.writeheader()
            writer.writerow(item)

    def pairs(scenario, source, profiles, test=False, password=False, keep=False):
        retained = {}
        for trial in range(args.runs + 1):
            for label, tool, extension, settings in rotate(profiles, trial):
                print(f"{scenario} / {source.name} / {trial} / {label}", flush=True)
                archive = work / f"{scenario}-{source.name}-{trial}-{label}.{extension}"
                with tempfile.TemporaryDirectory(dir=work) as folder:
                    dest = Path(folder) / "extracted"
                    create = timed(tool, "create", archive, settings, source.name, password=password)
                    read_flags = ()
                    if label.endswith("-1t"):
                        read_flags = ("--threads", "1") if tool == "Rove" else ("-mt1",)
                    integrity = timed(tool, "test", archive, read_flags, password=password) if test else None
                    extract = timed(tool, "extract", archive, read_flags, dest, password=password)
                    check(source, dest)
                    if extension == "zip" and not password:
                        with zipfile.ZipFile(archive) as zip_output:
                            if any(entry.flag_bits & 1 for entry in zip_output.infolist()):
                                raise ValueError(f"{tool} unexpectedly encrypted a plain ZIP")
                    if password and zip_aes_bits(archive) != [256]:
                        raise ValueError(f"{tool} did not create AES-256 ZIP")
                    record(create, scenario, source, tool, "create", trial, archive, label)
                    if integrity:
                        record(integrity, scenario, source, tool, "test", trial, archive, label)
                    record(extract, scenario, source, tool, "extract", trial, archive, label)
                if keep and trial == args.runs:
                    retained[tool] = archive
                else:
                    archive.unlink()
        return retained

    def shared(scenario, source, archives, password=False, cold=False):
        for producer, archive in archives.items():
            for trial in range(args.runs + 1):
                for tool in rotate(["Rove", "WinRAR"], trial):
                    print(f"{scenario} / {source.name} / {producer} archive / {trial} / {tool}", flush=True)
                    with tempfile.TemporaryDirectory(dir=work) as folder:
                        dest = Path(folder) / "extracted"
                        if cold:
                            sample = Path(folder) / archive.name
                            uncached_copy(archive, sample)
                        else:
                            sample = archive
                            sha256(sample)  # Read the same input immediately before each timing.
                        row = timed(tool, "extract", sample, path=dest, password=password)
                        check(source, dest)
                        record(row, scenario, source, tool, "extract", trial, sample, "default", producer)

    if args.suite == "read":
        for extension, flags in (
            ("7z", ["--mode", "custom", "--level", "5", "--solid", "--threads", "1"]),
            ("tar.zst", ["--mode", "custom", "--level", "3"]),
        ):
            archive = work / f"shared.{extension}"
            timed("Rove", "create", archive, flags, silesia.name)
            shared(f"{extension}-shared-warm", silesia, {"Rove": archive})
        print(f"Verified results: {csv_path}", flush=True)
        return

    zip_defaults = [
        ("smart", "Rove", "zip", ["--mode", "smart"]),
        ("normal", "WinRAR", "zip", ["-afzip", "-m3"]),
    ]
    for source in (logs, tiny, random_data):
        pairs("ZIP", source, zip_defaults, test=True)
    archives = pairs("ZIP", silesia, zip_defaults, test=True, keep=True)
    shared("ZIP-shared-warm", silesia, archives)
    shared("ZIP-shared-cold-copy", silesia, {"WinRAR": archives["WinRAR"]}, cold=True)
    pairs("ZIP-levels-1t", silesia, [
        *((f"level-{level}-1t", "Rove", "zip",
           ["--mode", "custom", "--level", str(level), "--threads", "1"]) for level in (0, 1, 5, 9)),
        *((f"level-{level}-1t", "WinRAR", "zip",
           ["-afzip", f"-m{level}", "-mt1"]) for level in (0, 1, 3, 5)),
        ("smart-1t", "Rove", "zip", ["--mode", "smart", "--threads", "1"]),
    ])
    pairs("Native-solid-1t", silesia, [
        ("7z-1t", "Rove", "7z", ["--mode", "custom", "--level", "5", "--solid", "--threads", "1"]),
        ("RAR5-1t", "WinRAR", "rar", ["-afrar", "-ma5", "-m3", "-s", "-md8m", "-mt1"]),
    ], test=True)
    secure = pairs("ZIP-AES256", protected, [
        zip_defaults[0], ("normal", "WinRAR", "zip", ["-afzip", "-m3", "-meza"]),
    ], test=True, password=True, keep=True)
    shared("ZIP-AES256-shared", protected, secure, password=True)
    print(f"Verified results: {csv_path}", flush=True)


if __name__ == "__main__":
    main()
