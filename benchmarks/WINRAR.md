# WinRAR 7.20 vs. Rove 0.1.0

Measured on December 14, 2026, on Windows 11 build 26300, Intel Core i7-11800H (8 cores, 16 threads), 16 GiB RAM and a Micron 2400 NVMe SSD. The machine was on its Silent power plan with normal background activity. Rove is the local x64 release build. WinRAR is the installed x64 7.20 build.

## ZIP with normal settings

Times include process startup. Each column pair is **Rove / WinRAR**. The archive sizes are in bytes; the time columns are in seconds.

| Input | Archive bytes | Create (s) | Test (s) | Extract (s) |
| --- | ---: | ---: | ---: | ---: |
| Repetitive JSONL, 12.72 MiB | 1,157,800 / 1,082,297 | 0.228 / 0.455 | 0.085 / 0.263 | 0.102 / 0.249 |
| 2,048 tiny CSV files, 0.80 MiB | 352,684 / 409,140 | 0.492 / 0.780 | 0.103 / 0.206 | 0.818 / 2.240 |
| Incompressible random data, 64 MiB | 67,109,086 / 67,119,398 | 0.333 / 1.358 | 0.088 / 0.529 | 0.118 / 0.467 |
| Silesia corpus, 202.12 MiB | 69,227,324 / 67,605,127 | 1.918 / 3.485 | 0.214 / 1.472 | 0.332 / 1.407 |

Rove created ZIPs **1.6–4.1× as fast** in these four workloads. WinRAR's default ZIP was 6.5% smaller on JSONL and 2.3% smaller on Silesia. Rove's ZIP was 13.8% smaller on tiny files, and both random-data archives were essentially the original size. Archive sizes include container overhead. On Silesia, default creation throughput was **105.4 / 58.0 MiB/s**; the resulting archives were **32.66% / 31.90%** of the original size.

## Single-thread ZIP compression sweep

All profiles use the same 202.12 MiB Silesia input and request one worker for both creation and extraction.

| Tool | Profile | Archive bytes | Create (s) | Extract (s) |
| --- | --- | ---: | ---: | ---: |
| Rove | Store | 211,939,918 | 0.408 | 0.229 |
| WinRAR | Store | 211,940,386 | 0.539 | 1.099 |
| Rove | Level 1 | 94,127,250 | 1.414 | 0.774 |
| WinRAR | Level 1 | 71,248,281 | 3.012 | 1.212 |
| Rove | Smart | 69,227,324 | 3.141 | 0.626 |
| Rove | Level 5 | 69,227,324 | 3.528 | 0.697 |
| WinRAR | Level 3 | 67,591,355 | 6.610 | 1.295 |
| Rove | Level 9 | 67,577,149 | 9.547 | 0.757 |
| WinRAR | Level 5 | 67,369,306 | 7.609 | 1.175 |

The closest compressed-size pair, **Rove level 9 versus WinRAR level 3**, differed by just 14,206 bytes (0.021%). **WinRAR took 31% less time to create its ZIP; Rove took 42% less time to extract its ZIP.** WinRAR level 5 produced the smallest ZIP in the sweep.

## CPU and memory

Silesia ZIP, normal settings. Each pair is **Rove / WinRAR**. Memory columns are the median of peak readings across trials.

| Operation | CPU time (s) | Peak working set (MiB) | Peak private commit (MiB) |
| --- | ---: | ---: | ---: |
| Create | 4.141 / 10.719 | 15.24 / 30.07 | 4.96 / 16.44 |
| Test | 0.500 / 1.328 | 13.93 / 24.48 | 3.66 / 8.29 |
| Extract | 0.906 / 1.391 | 14.07 / 24.48 | 3.78 / 8.29 |

## Extraction from identical archives

These are all 202.12 MiB of expanded Silesia input. Each pair is **Rove / WinRAR**.

| Archive and cache condition | Extract (s) | Throughput (MiB/s) |
| --- | ---: | ---: |
| WinRAR ZIP, warm | 0.307 / 1.442 | 657.6 / 140.2 |
| Rove ZIP, warm | 0.313 / 1.335 | 645.0 / 151.4 |
| WinRAR ZIP, fresh unbuffered copy | 0.474 / 1.703 | 426.3 / 118.7 |

On the same WinRAR ZIP, Rove delivered **4.69×** the extraction throughput warm and **3.59×** with a fresh unbuffered copy. On those cold-copy trials, the median volume-wide read counts were 67.8 MiB and 86.1 MiB respectively, versus 2.9 MiB and 21.1 MiB warm.

## Feature coverage

| Area | Rove 0.1.0 | WinRAR 7.20 |
|---|---|---|
| Archive creation | ZIP, 7z, TAR, TAR.ZST, GZIP, XZ and LZ4 | ZIP and RAR |
| Reading | The formats it creates, including unencrypted 7z volumes; no RAR | RAR and ZIP; also 7z, TAR, GZIP, XZ, Zstandard, ISO, CAB and others |
| Encryption | AES-256 ZIP creation and extraction; names remain visible | AES-256 ZIP; RAR can also encrypt filenames |
| Solid and split archives | Solid and split 7z; no split ZIP | Solid RAR, split RAR and ZIP, and RAR recovery volumes |
| Recovery and self-extracting archives | No archive repair, recovery records or SFX creation | RAR recovery records, repair and SFX creation |
| Desktop workflow | Browse, sort, search, test, extract and convert; ZIP size estimates and configurable resource limits | Browse, test, extract, convert and modify archives; benchmark and recovery tools |
| Distribution and license | Unsigned Windows preview, portable or per-user installer; MIT, free | Commercial Windows app; 40-day evaluation |

Rove's feature coverage is documented in [README.md](../README.md), [RELEASES.md](../RELEASES.md) and [SECURITY.md](../SECURITY.md). WinRAR coverage is from its installed help, release notes, `ReadMe.txt`, `Rar.txt` and `License.txt`. The performance runs do not test recovery, self-extracting archives, Explorer menus, GUI archive browsing, installer behavior or Zip64.

## Method

- Times are medians of five trials after one warmup, with tool order rotated. The archive tests invoke `rove.exe` and `WinRAR.exe` directly. The timing includes process startup, file I/O and finalization. All successful extractions had identical relative paths and SHA-256 file hashes, including the Unicode and empty entries in the protected ZIP fixture. Validation was outside the timer. An integrity test decodes data without writing extracted files.
- The normal ZIP comparison uses Rove Smart and WinRAR Normal (`-m3`), both with automatic worker selection. Rove started with its default 256 MiB codec planning budget. The separate ZIP level sweep and solid archive creation request one worker. Levels are specific to each tool. Both solid encoders target an 8 MiB dictionary; 7z uses LZMA2, while RAR5 uses WinRAR's own codec.
- The shared-input tests read identical archive bytes. Warm trials read the full archive before extraction. Cold-copy trials make a fresh unbuffered copy immediately before each extraction; this does not flush the operating system's entire cache. Drive counters cover the whole volume, including background activity.
- Working set is resident memory. Peak private commit is the Windows job's peak memory commitment. CPU seconds are process-tree CPU time; simultaneous cores can make this larger than elapsed time.
- Desktop startup is time to a visible, responsive main window. After a two-second settling period the script measures CPU over five seconds and samples memory at the end. First paint, OS-cold boot and handling a user-selected archive are outside this measurement.
- See the [reproduction commands](README.md#winrar-head-to-head).
