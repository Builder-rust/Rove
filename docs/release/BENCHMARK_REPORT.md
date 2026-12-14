# Rove v0.1.0-beta.1 Benchmark Report

All measurements were collected on Windows 11 x64 (Intel Core i7-11800H, 16 GiB RAM, NVMe SSD) using Windows Job Objects for process-tree memory and CPU accounting. Detailed raw data and scripts live in `benchmarks/`.

## Desktop Startup & Idle Memory (`benchmarks/BENCHMARKS.md`)

- **Archive manager**: 115 ms median startup (range 101–2,650 ms across 6 launches; first launch exceeded 300 ms, remaining 5 were below 300 ms), 13.79 MiB median working set, 1.73 MiB median private working set, 2.29 MiB median private commit.
- **Create archive dialog**: 174 ms median startup (range 150–233 ms), 13.89 MiB median working set, 1.75 MiB median private working set, 2.31 MiB median private commit.
- **Background processes after close**: 0 persistent Rove processes.

## Rove 0.1.0 vs. WinRAR 7.20 — ZIP Normal Settings (`benchmarks/WINRAR.md`)

Medians of 5 trials after 1 warmup (`rove.exe` Smart vs. `WinRAR.exe` `-m3`, automatic workers):

| Workload | Rove Create | WinRAR Create | Rove Extract | WinRAR Extract | Rove Test | WinRAR Test |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Repetitive JSONL (12.72 MiB) | 0.228 s | 0.455 s | 0.102 s | 0.249 s | 0.085 s | 0.263 s |
| 2,048 tiny CSV files (0.80 MiB) | 0.492 s | 0.780 s | 0.818 s | 2.240 s | 0.103 s | 0.206 s |
| Random data (64 MiB) | 0.333 s | 1.358 s | 0.118 s | 0.467 s | 0.088 s | 0.529 s |
| Silesia corpus (202.12 MiB) | 1.918 s | 3.485 s | 0.332 s | 1.407 s | 0.214 s | 1.472 s |

- **Silesia ZIP peak memory (Rove / WinRAR)**: Create `15.24 / 30.07 MiB` working set (`4.96 / 16.44 MiB` private commit); Extract `14.07 / 24.48 MiB` working set (`3.78 / 8.29 MiB` private commit).
- **Compression ratio trade-off**: On Silesia normal settings, WinRAR produced a 2.3% smaller archive (`67,605,127` vs. `69,227,324` bytes); on tiny CSV files, Rove produced a 13.8% smaller archive (`352,684` vs. `409,140` bytes).

## Matched-Ratio & 7-Zip Comparisons

- On the 44.4 MiB mixed corpus (`benchmarks/BENCHMARKS.md`), Rove extracted in `0.220 s` vs. 7-Zip `26.01` (`0.261 s`) and WinRAR `7.20` (`0.387 s`).
- On single-thread Silesia (`benchmarks/WINRAR.md`), Rove level 9 (`67,577,149` bytes) vs. WinRAR level 3 (`67,591,355` bytes) differed by 0.021% in size; WinRAR was 31% faster on creation (`6.610 s` vs. `9.547 s`), while Rove was 42% faster on extraction (`0.757 s` vs. `1.295 s`).
