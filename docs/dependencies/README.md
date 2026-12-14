# Reproducing the Windows dependency review

Run from the project root on the Windows x64 build host with Python 3.11 or later, Cargo, and [cargo-audit 0.23.0](https://github.com/rustsec/rustsec/releases/tag/cargo-audit%2Fv0.23.0). No Python packages are needed. If cargo-audit is absent, install it once with `cargo install cargo-audit --version 0.23.0 --locked`.

```powershell
. ./dev.ps1
python scripts/audit.py
```

The command updates [the distribution notices](../../THIRD_PARTY_NOTICES.md), [the CycloneDX 1.5 inventory](sbom.cdx.json), and [the RustSec report](rustsec.json). It uses the default features of the two shipping packages for the Windows MSVC target. The inventory includes build tools and proc macros, so some listed packages are absent at runtime. Hashes identify registry source packages from Cargo.lock. The native Zstandard version is recorded in the zstd-sys version. Installation tooling and the operating system are outside this Cargo inventory.

Security checks cover **all** packages in Cargo.lock, including development and other platform dependencies. The report records the advisory database revision and SHA-256 of the UTF-8 lockfile with LF endings. A reported vulnerability makes the command fail. Review warnings separately. RustSec checks known advisories only and cannot establish the absence of defects. Review the bundled C library separately against [Zstandard security advisories](https://github.com/facebook/zstd/security/advisories).

The cached option `python scripts/audit.py --offline` uses the database in `.tools/advisories` and skips the check for withdrawn crate versions. Re-run online for release. The archive applications do not contact these services.

## Notice sources

The generator gathers notice files from installed packages. For packages missing license files, the following links identify the repository revisions used to populate [supplements](supplements). Preserve these files in source control. Recheck the upstream project at its new commit on any upgrade.

| Package family | License source |
| --- | --- |
| egui and epaint | [MIT](https://github.com/emilk/egui/blob/44cdd653e2317d300fb8a6c9c36b03f23991e803/LICENSE-MIT) and [Apache](https://github.com/emilk/egui/blob/44cdd653e2317d300fb8a6c9c36b03f23991e803/LICENSE-APACHE) |
| clipboard-win | [Boost](https://github.com/DoumanAsh/clipboard-win/blob/a71229f8eab05000491982a0e6b4b3e66b3e0c6c/LICENSE) |
| profiling | [MIT](https://github.com/aclysma/profiling/blob/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT) and [Apache](https://github.com/aclysma/profiling/blob/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-APACHE) |
| gl_generator and khronos_api | [Generator](https://github.com/brendanzab/gl-rs/blob/ea503e8d5fb6d73c6030e6191ce738cd3bf3433e/LICENSE) and [registry](https://github.com/brendanzab/gl-rs/blob/f150967b1c44ae888e6676f93f639ebc82771bdc/LICENSE) |

Font copyright strings come from the embedded TrueType name records and the accompanying license files. This process flags unfamiliar license identifiers for review. Check embedded data, native dependencies, changed license expressions and supplemental notices manually when updating packages.
