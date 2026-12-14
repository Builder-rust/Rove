# Rove

**Powerful compression. Minimal footprint.**

A free, offline Windows x64 archive manager built in Rust. Rove is an independent project. The desktop app and command line share one lossless engine. No ads, analytics, accounts, subscriptions or paid features. Keeping this project free and open source is project policy. Original code is available under the [MIT license](LICENSE).

## Download & Install (`v0.1.0-beta.1`)

| File | Purpose | Size |
| --- | --- | ---: |
| `RoveSetup-x64.exe` | Recommended lightweight online installer | ~0.85 MiB |
| `RoveSetup-Offline-x64.exe` | Complete offline installer | ~5.00 MiB |
| `Rove-Portable-Windows-x64.zip` | Run without installation | ~4.26 MiB |
| `SHA256SUMS.txt` | Download integrity verification | — |

This beta release is **unsigned**. Windows may display publisher or SmartScreen warnings. Verify the SHA-256 digest against a trusted copy of `SHA256SUMS.txt` before running a download. Keep Windows security protections enabled.

- **Online / Offline Installer**: Run `RoveSetup-x64.exe` (or `RoveSetup-Offline-x64.exe`). Default location: `%LOCALAPPDATA%\Programs\Rove`.
- **Portable**: Extract `Rove-Portable-Windows-x64.zip`, then open **rove-desktop.exe** or run **rove.exe**. No setup or network connection is required.

## Verified Performance (`benchmarks/WINRAR.md`, `benchmarks/BENCHMARKS.md`)

Measured on Windows 11 x64 (Intel Core i7-11800H, 16 GiB RAM, NVMe SSD), medians of 5 trials after 1 warmup (`rove.exe` Smart vs. `WinRAR.exe` `-m3`, ZIP normal settings):

| Workload | Rove Create | WinRAR Create | Rove Extract | WinRAR Extract |
| --- | ---: | ---: | ---: | ---: |
| Repetitive JSONL (12.72 MiB) | 0.228 s | 0.455 s | 0.102 s | 0.249 s |
| 2,048 tiny CSV files (0.80 MiB) | 0.492 s | 0.780 s | 0.818 s | 2.240 s |
| Random data (64 MiB) | 0.333 s | 1.358 s | 0.118 s | 0.467 s |
| Silesia corpus (202.12 MiB) | 1.918 s | 3.485 s | 0.332 s | 1.407 s |

- **Idle desktop memory**: `13.79 MiB` median working set (`1.73 MiB` private working set, `2.29 MiB` private commit), `115 ms` median warm startup, `0` persistent processes after closing.
- See [benchmarks/WINRAR.md](benchmarks/WINRAR.md) and [benchmarks/BENCHMARKS.md](benchmarks/BENCHMARKS.md) for matched-ratio comparisons, 7-Zip results, and raw CSV data.

## Desktop

Choose **Add** to create an archive, then select your files or add folders. **General** shows the format, applicable compression settings, and optional archive testing. **Advanced** controls the codec planning budget and worker limit. For ZIP, it can sample the inputs and recommend a profile for a desired total size; the estimate is advisory and does not change the source files. **Files** reviews or removes selected inputs, **Security** sets an AES-256 ZIP password, and **Comment** stores a ZIP archive comment.

Supported containers include ZIP, 7z, RAR/RAR5, TAR, TAR.ZST, GZIP, XZ and LZ4. RAR creation, extraction, testing and atomic delete/rename/comment edits use the pure-Rust `rar-rs` backend under its BSD license; RAR1.3/1.4 editing and RAR compression beyond the supported crate surface remain outside this preview.

Choose **Open** to browse an archive. Double-click a folder to navigate, click a column heading to sort, or search the current folder. **Extract**, **Test**, and **Convert** operate on the entire archive. Extraction uses a new destination folder. Conversion keeps the original and tests the output before publishing it; the result is unencrypted and may omit format-specific metadata.

For 7z, **Split into volumes** sets a maximum size per part, independently of any target total size. Enter a decimal size with your locale's decimal separator and select a unit, or choose a preset such as **FAT32 safe (4095 MiB)**. A set can contain up to 10,000 parts. Keep them together and open `Archive.7z.001` to browse, test, extract or convert.

## Command line

PowerShell examples from the portable directory use an existing folder named `photos`. Pick a new name for each output.

```powershell
.\rove.exe create photos.zip .\photos --mode smart
.\rove.exe list photos.zip
.\rove.exe test photos.zip
.\rove.exe extract photos.zip .\restored --limit-mb 4096
.\rove.exe create photos.7z .\photos --mode maximum --solid --memory-mb 512
.\rove.exe create backup.7z .\photos --volume-bytes 3900000000
.\rove.exe test backup.7z.001
.\rove.exe create files.tar.zst .\photos .\README.md --threads 2
.\rove.exe create private.zip .\README.md --password
.\rove.exe test private.zip --password
.\rove.exe create README.md.gz .\README.md
```

Progress and errors go to standard error. Listings go to standard output. Failures return a nonzero exit code. Use Ctrl+C for cooperative cancellation. The password option prompts without echo. ZIP encryption leaves names visible.

| File extension | Creation | Reading and testing |
| --- | --- | --- |
| .zip | Store or DEFLATE per file, optional AES-256 | Store, DEFLATE and compatible ZIP AES |
| .7z | LZMA2, optional solid groups of up to 256 entries | Supported unencrypted 7z methods including LZMA2 |
| .7z.001, .002, … | Numbered 7z volumes; open the first part | Contiguous 7z volume sets, including those created by 7-Zip |
| .tar | Uncompressed files and folders | Standard files and directories with bounded extended names |
| .tar.zst | TAR with Zstandard checksum | Streamed TAR and frame validation |
| .gz, .xz, .lz4 | One file | Output named after the archive minus its last suffix |

For example, `report.txt.gz` extracts to `report.txt`. Compressing a .tar.gz as GZIP has one layer per operation. TAR headers carry checksums, but plain TAR carries no file data checksum. Test checks what the format records. Keep separate cryptographic hashes for important data.

**Smart** samples up to 8 KiB per eligible ZIP file and considers signatures, extensions, size and entropy. It stores likely compressed data and very small files. Other formats choose compatible levels and resources based on input size and codec constraints. **Turbo**, **Balanced**, **Maximum** and **Eco** prioritize speed, a fixed middle level, size and reduced resources respectively. **Custom** accepts a level and worker limit. Override with `--level 0..9` (ZIP 0 stores) or `--level 1..19` for TAR.ZST. TAR and LZ4 have no adjustable level. Use `--method auto` or the appropriate method among store, deflate, lzma2, zstd, xz and lz4. A method never changes the requested container. ZIP without a password can process multiple files in parallel. Parallel ZIP needs space for temporary streams as well as the final archive.

The default memory target is 256 MiB. It controls codec planning, not total application working set. Eco limits the budget to 128 MiB and one worker. Threads default to automatic. Worker counts can be reduced for small inputs or limited resources. Extraction defaults to 64 GiB of expanded data. See [security and limitations](SECURITY.md) before using untrusted archives.

## Multiple archives and passwords

With the modern Explorer integration, selecting multiple archives can start a separate extraction for each archive. Rove prompts for each protected ZIP and lets you retry an incorrect password. Passwords entered in the UI are kept in memory for the operation.

During extraction and testing, the progress window shows the current entry, bytes processed, and elapsed time. The benchmark scripts record timing, working set and private memory for matched workloads.

## Build and verify

Use 64-bit Windows, stable Rust with the MSVC target, Visual C++ Build Tools with a Windows SDK and PowerShell 7. A local installation in .tools can be selected with the first command. A system Rust installation works too.

```powershell
. ./dev.ps1
cargo build --release --workspace --locked
cargo test --release --workspace --locked
./benchmarks/Test-Interop.ps1
./installer/package.ps1
```

Release builds also create `target/release/rove-build.json` and
`installer/Verify-RoveBuild.ps1` rejects an installed executable that differs
from the recorded build. Authenticode signing changes a local executable's
SHA-256, so release verification records separate unsigned and signed hashes.
Never copy a desktop executable from another build into the installer or
portable staging folder. Run the invariant before every release:

```powershell
./installer/Verify-RoveBuild.ps1
./installer/Verify-RoveBuild.ps1 -RequireInstalled
```

The binaries are in `target/release`. Packaging uses the pinned Inno Setup toolchain and writes a portable ZIP, setup executable and SHA-256 manifest to `dist`. The interoperability tests require 7-Zip. Building from scratch needs the dependencies. The app operates offline.

The GUI and CLI call archive-core. The adaptive-engine and resource-manager crates choose settings. Archive-codecs wraps stream libraries, archive-formats handles 7z and TAR, and archive-security validates paths. The ZIP adapter lives in archive-core. Zstandard uses the native C library via zstd-sys. See THIRD_PARTY_NOTICES.md and the CycloneDX SBOM for dependencies.

See the source distribution for [research](docs/RESEARCH.md), [benchmarks](benchmarks/REPORT.md), [dependency audit](docs/dependencies/README.md) and [contribution guidelines](CONTRIBUTING.md).
