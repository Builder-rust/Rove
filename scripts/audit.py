"""Generate Windows distribution notices and CycloneDX, then audit all of Cargo.lock.

Python 3.11+, Rust/Cargo and cargo-audit 0.23. Run after building both binaries.
Use --offline only after caching dependencies and the RustSec advisory database.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tomllib
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/dependencies"
TARGET = "x86_64-pc-windows-msvc"
LICENSE = re.compile(r"^(?:un)?licen[cs]e|^copyright|^copying|^notice", re.I)
REVIEWED = set("""
0BSD Apache-2.0 BSD-2-Clause BSD-3-Clause BSL-1.0 CC0-1.0 ISC MIT MIT-0 OFL-1.1
Ubuntu-font-1.0 Unicode-3.0 Unlicense Zlib AND OR
""".split())


def dump(path, obj):
    path.write_text(json.dumps(obj, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def graph(flags):
    # Metadata alone can include optional and test-only packages. The tree supplies
    # the resolved edges that actually build the two Windows products.
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET, *flags
    ]))
    by_id = {(p["name"], p["version"]): p for p in meta["packages"]}
    tree = subprocess.check_output([
        "cargo", "tree", *flags, "--target", TARGET, "--edges", "normal,build",
        "--package", "archive-cli", "--package", "archive-gui", "--prefix", "depth",
        "--format", "{p}", "--color", "never"
    ], encoding="utf-8")
    edges, parents = {}, []
    for line in tree.splitlines():
        if not line:
            continue
        depth, name, version = re.fullmatch(r"(\d+)(\S+) v(\S+).*", line).groups()
        key = name, version
        parents = parents[:int(depth)]
        if parents:
            edges[parents[-1]].add(key)
        edges.setdefault(key, set())
        parents.append(key)
    return {key: by_id[key] for key in sorted(edges)}, edges


def license_texts(root, name):
    files = [f for f in root.rglob("*") if f.is_file() and LICENSE.match(f.name)]
    # zstd is distributed under the BSD option in zstd/LICENSE.
    if name == "zstd-sys":
        files.remove(root / "zstd/COPYING")
    if name == "rar-rs":
        files.append(root / "THIRD_PARTY_LICENSES.md")
    if not files:
        # Some monorepos publish only their crate subdirectory. Supplements were
        # retrieved from the repository root at the crate's .cargo_vcs_info.json SHA.
        rev = json.loads((root / ".cargo_vcs_info.json").read_text())["git"]["sha1"]
        files = list((OUT / "supplements").glob(f"*-{rev[:8]}-LICENSE*.txt"))
        if not files:
            raise ValueError(f"Missing license for {root.name} at {rev}")
    if name == "epaint_default_fonts":
        files.extend((root / "fonts").glob("*.txt"))
        # Copyright fields in the shipped TrueType name tables (name ID 0).
        yield "Hack-Regular.ttf", "Copyright (c) 2018 Source Foundry Authors / Copyright (c) 2003 by Bitstream, Inc. All Rights Reserved."
        yield "NotoEmoji-Regular.ttf", "Copyright 2013 Google Inc. All Rights Reserved."
        yield "Ubuntu-Light.ttf", "Copyright 2011 Canonical Ltd.  Licensed under the Ubuntu Font Licence 1.0"
    if name == "khronos_api":
        yield "api/xml/gl.xml", "Copyright (c) 2013-2018 The Khronos Group Inc."
    if name == "gl_generator":
        yield "lib.rs", "Copyright 2015 Brendan Zabarauskas and the gl-rs developers"
    for path in sorted(files):
        base = root if path.is_relative_to(root) else OUT
        yield path.relative_to(base).as_posix(), path.read_text(encoding="utf-8-sig").strip()


def generate(pkgs, edges, lock):
    checksums = {(p["name"], p["version"]): p["checksum"]
                 for p in tomllib.loads(lock)["package"] if "checksum" in p}
    texts, components, rows = {}, [], []
    refs = {(n, v): f"pkg:cargo/{n}@{quote(v)}" if p["source"] else f"workspace:{n}"
            for (n, v), p in pkgs.items()}
    for key, pkg in pkgs.items():
        name, version = key
        component = {"bom-ref": refs[key], "name": name, "version": version,
                     "type": "application" if name in ("archive-gui", "archive-cli") else "library"}
        components.append(component)
        if not pkg["source"]:
            continue
        expr = (pkg["license"] or "").replace("/", " OR ")
        if name == "rar-rs" and version == "0.22.0":
            # The crate declares only the terms of its original contributions.
            # Its shipped NOTICE and source inventory identify Apache-2.0 ports.
            expr = "BSD-2-Clause AND Apache-2.0"
        unknown = set(re.findall(r"[\w.-]+", expr)) - REVIEWED
        if unknown or not expr:
            raise ValueError(f"Review license of {key} before distribution: {expr}")
        component.update(purl=refs[key], licenses=[{"expression": expr}],
                         hashes=[{"alg": "SHA-256", "content": checksums[key]}])
        references = []
        for file, body in license_texts(Path(pkg["manifest_path"]).parent, name):
            if not body:
                raise ValueError(f"Empty notice for {name} in {file}")
            number = texts.setdefault(body, len(texts) + 1)
            references.append(f"[{file}](#text-{number})")
        rows.append(f"| [{name} {version}](https://crates.io/crates/{name}/{version}) | {expr} | {', '.join(references)} |")

    report = [
        "# Third-party notices", "",
        f"Windows x64 CLI and GUI, including build dependencies. {len(rows)} registry packages.",
        "The table links to complete license and notice texts below. Identical texts appear once.",
        "The expressions record upstream terms. A choice of licenses is shown as OR.",
        *(["The embedded fonts have additional terms in the epaint_default_fonts entry."]
          if any(name == "epaint_default_fonts" for name, _ in pkgs) else []),
        "",
        "Zstandard uses the native C library through zstd-sys under its BSD option.",
        "The rar-rs 0.22.0 crate has BSD-2-Clause contributions and incorporates Apache-2.0 ports.",
        "Its Cargo revision is d38443e4fff404ef65ad7360b47dac2fb08aa484; see its shipped source inventory for attribution.",
        "The Rust compression backends may use assembly or CPU intrinsics.",
        "The native GUI uses Windows system libraries.",
        "No 7-Zip or WinRAR executable or DLL is included.", "",
        "Generated with `python scripts/audit.py` from Cargo.lock and the Windows dependency tree.",
        "Supplemental licenses for crates that omit them come from the repository root at the",
        "Git revision recorded by Cargo. Their filenames include the abbreviated commit ID.", "",
        "| Package | Applicable license terms | Texts |", "| --- | --- | --- |", *rows, ""
    ]
    for body, number in texts.items():
        report.extend([f"## Text {number}", "", "~~~~text", body, "~~~~", ""])
    (ROOT / "THIRD_PARTY_NOTICES.md").write_text("\n".join(report), encoding="utf-8", newline="\n")
    dump(OUT / "sbom.cdx.json", {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"properties": [{"name": "cargo:target", "value": TARGET}]},
        "components": components,
        "dependencies": [{"ref": refs[k], "dependsOn": sorted(refs[d] for d in edges[k])} for k in pkgs]
    })
    print(f"{len(rows)} external packages, {len(texts)} distinct notices")


def main():
    os.chdir(ROOT)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="Reuse cached data and skip yanked checks")
    offline = parser.parse_args().offline
    lock = Path("Cargo.lock").read_text(encoding="utf-8")
    pkgs, edges = graph(["--locked"] + (["--offline"] if offline else []))
    generate(pkgs, edges, lock)
    args = ["cargo", "audit", "--json", "--db", ".tools/advisories"]
    if offline:
        args.extend(["--no-fetch", "--no-yanked"])
    result = subprocess.run(args, stdout=subprocess.PIPE)
    if not result.stdout:
        raise SystemExit("No RustSec report. Check cargo-audit installation and network access.")
    report = json.loads(result.stdout)
    if Path("Cargo.lock").read_text(encoding="utf-8") != lock:
        raise SystemExit("Cargo.lock changed. Repeat the audit.")
    dump(OUT / "rustsec.json", {
        "cargoAudit": subprocess.check_output(["cargo", "audit", "--version"], encoding="utf-8").strip(),
        "lockSha256Lf": hashlib.sha256(lock.encode()).hexdigest(),
        "yankedCheckRequested": not offline, "report": report
    })
    warnings = [w for items in report["warnings"].values() for w in items]
    print(f"RustSec vulnerabilities = {report['vulnerabilities']['count']}, warnings = {len(warnings)}")
    for item in report["vulnerabilities"]["list"] + warnings:
        print(item["package"]["name"], (item.get("advisory") or {}).get("id", item.get("kind")))
    raise SystemExit(result.returncode or int(report["vulnerabilities"]["found"]))


if __name__ == "__main__":
    main()
