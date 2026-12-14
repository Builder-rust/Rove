# Rove preview measurements

For the newer direct comparison with WinRAR 7.20, see [WinRAR vs. Rove](WINRAR.md).

This was a local Windows development run on a Core i7-11800H with 16 logical processors. Other development work was in progress. Three measurements followed one warmup per tool. The table shows median wall times with startup and Smart sampling included. Each extracted tree matched its input by SHA-256 and relative filename, including the warmup. Archive sizes in the table are bytes. All rows use ZIP.

| Input | Tool | Archive bytes | Create ms | Extract ms | Create MiB/s | Extract MiB/s |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| JSONL | Rove Smart | 1,157,788 | 207 | 112 | 61.55 | 113.88 |
| JSONL | Rove Balanced | 1,157,122 | 240 | 109 | 52.91 | 116.60 |
| JSONL | 7-Zip 26.01 | 946,894 | 1,675 | 141 | 7.59 | 90.08 |
| JSONL | Windows bsdtar | 1,144,885 | 437 | 123 | 29.12 | 103.79 |
| Mixed | Rove Smart | 9,653,933 | 349 | 1,344 | 30.74 | 7.99 |
| Mixed | Rove Balanced | 9,656,506 | 634 | 1,376 | 16.94 | 7.81 |
| Mixed | 7-Zip 26.01 | 9,586,127 | 881 | 599 | 12.20 | 17.94 |
| Mixed | Windows bsdtar | 9,632,004 | 764 | 379 | 14.05 | 28.35 |

### Reading the results

- The 13,333,440-byte JSONL workload favored 7-Zip on size. Smart produced a 22% larger archive. Different output sizes preclude a matched-ratio speed claim.
- On the 11,264,264-byte mixed set, Smart took about 45% less creation time than Balanced and saved 2,573 more bytes. 7-Zip identified DEFLATE for one file and Store for the remaining entries in the sampled Smart ZIP. This workload deliberately combines a compressible executable, tiny CSV files and an archive containing random bytes.
- Mixed extraction is a priority for profiling. Rove Smart took about 2.2 times as long as 7-Zip here. Rove's highest observed working set across these CLI benchmark processes was 7,049,216 bytes. Sampling can miss short peaks.
- No claim of a 20–50% win over existing tools follows from this run. Repeat on an otherwise idle machine with more iterations, corpora and comparable output sizes. Silesia, WinRAR, the reference zstd CLI and third-party Rust tools were outside this run.

See [raw timings and process counters](raw.csv), [host and CLI build metadata](host.json) and [method and reproduction](README.md). The hashes identify the exact development snapshots tested. Later release builds can differ.


### Desktop launch and idle sample

The [desktop build](desktop.csv) reached a visible, responsive window titled “Rove  •  Archive manager” in 4,388 ms, 1,118 ms and 1,005 ms. Median working set after settling was 111.4 MiB. Over five-second idle intervals the process consumed 0–15.625 ms of CPU time per trial, or up to 0.020% of machine capacity. Each instance closed normally. The sub-second startup and 50 MB idle memory targets remain unmet. These figures measure a developer build on one system and include an initial launch from a new path. Disk cache and graphics initialization were uncontrolled.

### Functional checks

Test-Interop.ps1 verified round trips with 7-Zip as an independent reader and writer of ZIP, 7z, TAR, GZIP and XZ. 7-Zip also extracted a solid 7z archive and the two layers of a TAR.ZST archive. Rove extracted a TAR.ZST produced by Windows bsdtar. PowerShell Expand-Archive read the Rove ZIP. LZ4 had only a Rove-to-Rove SHA-256 check. Standard corruption, path and output protection cases passed. The optional ZIP64 fixture was outside this run.
