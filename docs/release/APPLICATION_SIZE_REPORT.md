# Rove Application Size & Compression Report

## 1. Release Profile Optimization (`Cargo.toml`)

Enabling `lto = "thin"` and `codegen-units = 1` with `strip = true` and `+crt-static`:

| Binary | Before LTO | After `lto = "thin"`, `codegen-units = 1` | Reduction |
| --- | ---: | ---: | ---: |
| `rove.exe` | 8,335,360 B (7.95 MiB) | 5,402,112 B (5.15 MiB) | -35.2% (-2.80 MiB) |
| `rove-desktop.exe` | 3,801,088 B (3.63 MiB) | 4,909,056 B (4.68 MiB) | +1.05 MiB (inlined) |
| **Combined Executables** | **12,136,448 B (11.57 MiB)** | **10,311,168 B (9.83 MiB)** | **-15.0% (-1.74 MiB)** |

Performance check after LTO: `rove.exe test target\silesia-benchmark.zip` completed 211,938,580 bytes in **0.389 s**.

## 2. Runtime Package Compression Comparison

Measured on the minimal runtime closure (`rove-desktop.exe`, `rove.exe`, `Rove.ico`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `README.md`, `SECURITY.md` — `10,630,485` bytes raw after LTO):

| Format | Compressed Size | Extract Time (Rove CLI) | Bootstrap Overhead | Selected |
| --- | ---: | ---: | --- | --- |
| **ZIP (DEFLATE)** | **4,452,547 B (4.25 MiB)** | **~51 ms** | Minimal (`flate2` + `zip`, zero C deps) | **Yes** |
| TAR.ZST (Zstd) | 3,907,220 B (3.73 MiB) | 56.6 ms | Requires `zstd-sys` C library | No |
| 7z (LZMA2 solid) | 2,212,101 B (2.11 MiB) | 197.3 ms | Requires `sevenz-rust2` + `lzma-rust2` | No |

ZIP (DEFLATE) meets the `< 10 MB` runtime package target (`4.25 MiB`) while keeping the native online installer (`RoveSetup-x64.exe`) at **890,880 bytes (0.85 MiB)** — well under the `< 2 MB` target.

## 3. Target Summary

| Artifact | Target | Actual | Status |
| --- | ---: | ---: | --- |
| Online installer (`RoveSetup-x64.exe`) | < 2 MB | 890,880 B (0.85 MiB) | Met |
| Compressed runtime (`Rove-Runtime-x64.zip`) | < 10 MB | 4,452,547 B (4.25 MiB) | Met |
| Installed application | < 25 MB | ~10.14 MiB | Met |
| Idle desktop RAM (`BENCHMARKS.md`) | < 20 MB | 13.79 MiB working set (1.73 MiB private WS) | Met |
| Persistent background processes | 0 | 0 | Met |
