# Silesia benchmark protocol

Use PowerShell 7.2 or newer, a Windows x64 release build of Rove, 7-Zip and about 15 GiB free for one complete run. Keep the machine on the same power profile throughout. The harness writes only to a unique subdirectory of `target/qa`. It retains all measured archives and extracted trees so the results can be checked independently.

```powershell
./benchmarks/Measure-Silesia.ps1 -Download -Runs 3
./benchmarks/Summarize-Silesia.ps1 -Raw ./target/qa/<run-id>/raw.csv
```

The first command prints the run directory. Substitute that directory for the placeholder in the second command. Use `-SilesiaZip C:\bench\silesia.zip` in place of `-Download` for an offline run. To run just one format, add `-Formats zip` or `-Formats 7z`. Specify `-Rove` and `-SevenZip` if the executables are elsewhere. Only `-Download` makes a network request. Rove itself always runs offline.

## Corpus identity and rights

The [Silesia author’s page](https://sun.aei.polsl.pl/~sdeor/index.php?page=silesia) identifies the benchmark’s constituent works and publishes file sizes and MD5 identifiers. The harness first checks the [original ZIP](https://sun.aei.polsl.pl/~sdeor/corpus/silesia.zip) against the SHA-256 also recorded in the [Cram benchmark](https://github.com/lukr54/cram/blob/main/BENCHMARKS.md). It then checks all twelve names, their combined size of 211,938,580 bytes and their individual identifiers. It records a SHA-256 for every input and verifies extracted paths and SHA-256 values after every round. MD5 is used only to confirm that these are the files listed by the corpus author.

The source describes the corpus as a lossless compression benchmark. It does not state a single permissive redistribution license for the collection. The component works retain their own terms. Use the original source for local benchmarking. This repository and its release packages contain measurements and file digests only. Keep the corpus, executable samples and all copies out of published artifacts. The script treats the files as bytes and never executes them.

## Timed work

Every archive contains a top-level directory. Rove uses one worker and a 256 MiB codec budget. Every 7-Zip invocation requests one worker. The comparisons use these workloads and settings.

- **ZIP** includes all twelve files. Smart may choose Store or DEFLATE per entry. The fixed Rove levels are 1, 5 and 9. The 7-Zip DEFLATE levels are 1, 3 and 5. Smart includes classifier sampling. Level 5 is the fixed control for this Rove build on this corpus. Level numbers cannot equate settings across implementations.
- **7z** includes three files, `samba`, `xml` and `osdb`, totaling 37,037,364 bytes. This mixes source code, XML and a database. Both archivers use solid LZMA2, level 5 and an 8 MiB dictionary. 7-Zip filters are disabled. Encoders may still differ in file ordering, parsing and match finding.
- **TAR.ZST** is optional and uses all twelve files. Supply `-Formats tar.zst -Zstd C:\bench\zstd.exe` with the reference [Zstandard CLI](https://github.com/meta/zstd/releases/tag/v1.6.0). Rove streams TAR directly through Zstandard at level 3. The reference pipeline writes a Rove TAR and then uses `zstd -3 --single-thread`. On extraction it runs `zstd -d --single-thread` followed by Rove TAR extraction. The summary includes both phases on each side and the raw CSV separates them. Temporary TAR I/O, process count, frame content size and encoder configuration can differ. This is a workflow comparison. It cannot isolate differences in the codec itself.

The order rotates once per round. Trial zero is a warmup and remains in the CSV for transparency. Summaries omit it. Input hashing primes the OS cache and no flush is requested. Each timing includes CLI startup, directory scanning, file reads and writes, progress handling, output finalization and program exit. Verification is outside these intervals. A mismatch stops the run. A fresh executable copy is pinned at startup. SHA-256 values, hardware details and versions are in each run's metadata file.

`WallMs` comes from a high-resolution stopwatch. `CpuMs` is process CPU time and `CpuPercentOfMachine` divides by elapsed time and logical processor count. The parent requests samples at about 10 ms intervals. OS scheduling can stretch the interval, so check the actual sample count. Working set uses the highest observed OS peak reading, private bytes use the largest current private allocation observed. Late spikes can be missed. Blank samples mean unavailable counters. The summary reports median times, ranges, uncompressed MiB divided by median seconds and the largest observed memory figures over measured trials.

Treat near-matched sizes separately from exact byte matches. Compare algorithms only after also checking the resulting byte count. A smaller or faster result on this corpus does not establish an advantage on other workloads.
