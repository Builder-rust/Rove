# Rove native preview benchmarks — 14 December 2026

These are local Windows x64 development measurements on one host. Each archive operation used a Windows Job Object to measure the whole process tree. The desktop figures use Windows working-set and commit counters. No working sets were trimmed.

## Desktop startup and idle

Six launches per window. Startup is process launch to the first visible window. Memory was sampled after 550 ms of settling.

| Window | Median startup | Startup range | Median working set | Median private working set | Median private commit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Archive manager | 115 ms | 101–2,650 ms | 13.79 MiB | 1.73 MiB | 2.29 MiB |
| Create archive | 174 ms | 150–233 ms | 13.89 MiB | 1.75 MiB | 2.31 MiB |

All twelve windows closed and their processes exited. The first manager launch exceeded 300 ms; the other five were below it.

## Matched ZIP workload

The same 44,420,072-byte corpus of generated JSONL, incompressible data and small text files was used by all tools. Each tool ran once as a warmup and three times for measurement. Compression used one worker and normal/midrange DEFLATE settings; the engines' levels do not guarantee identical compressed sizes. Extraction used the **same** ZIP for every tool. Every extraction and every independently decoded compressor output matched the input filenames and SHA-256 hashes.

| Tool | Archive bytes | Create | Create MiB/s | Extract | Extract MiB/s | Create / extract CPU seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rove | 11,291,286 | 0.680 s | 62.3 | 0.220 s | 192.7 | 0.609 / 0.141 |
| 7-Zip 26.01 | 11,035,358 | 3.418 s | 12.4 | 0.261 s | 162.1 | 3.063 / 0.219 |
| WinRAR 7.20 | 10,982,233 | 1.309 s | 32.4 | 0.387 s | 109.5 | 1.219 / 0.313 |

| Tool | Create peak working set / private commit | Extract peak working set / private commit |
| --- | ---: | ---: |
| Rove | 13.89 / 3.11 MiB | 12.92 / 2.43 MiB |
| 7-Zip | 21.46 / 9.48 MiB | 16.13 / 3.87 MiB |
| WinRAR | 27.71 / 10.78 MiB | 24.48 / 8.27 MiB |

Tables show medians. Rove extracted this ZIP about 16% faster than 7-Zip and 43% faster than WinRAR, with a larger archive on creation. This single workload does not establish a general 50% advantage.

Measured CLI SHA-256: `5af4bb6318aaaa5b0b1ae3520d934b247412daafa3f616c10b4898af1e8d2de4`. Measured desktop SHA-256: `dc2cca41d0095a3b7b015313c03edc5659b6991c24265a1a775dd81d588bb96d`. These measurements preceded the final fix for publishing to long Windows paths.

## Interoperability and UI checks

- GUI creation and hash-checked extraction passed for ZIP, 7z, TAR, TAR.ZST, GZIP, XZ, and LZ4. 7-Zip and the reference LZ4 bindings independently checked the outputs.
- ZIP64 and 7z volumes from an input larger than 4 GiB independently decoded to the original SHA-256. Rove and 7-Zip both read Rove's numbered volumes, and Rove read 7-Zip volumes with different part lengths.
- Multipart tests covered missing and damaged volumes, Unicode names, exact limits, an 11-byte part size, and cancellation cleanup.
- The generated AES ZIP exercised password confirmation, wrong-password retry and extraction. The supplied Telegram ZIP requires its own password; its contents were not tested.
- Light and dark Create tabs were captured from the native app. Child bounds were tested through the DPI-change handler at 100%, 125%, 150%, 175%, and 200%; this does not replace checks on physical monitors at each scale.
- The isolated SDK COM host verified all nine Explorer commands. It did not install or register the unsigned package.
