# Rove Storage Audit Report

## Measured Workspace Breakdown

| Directory / Category | Files | Current Size | Status / Classification |
| --- | ---: | ---: | --- |
| `target/debug` | — | 9,269.23 MiB | Reclaimable (debug artifacts, PDBs, incremental cache) |
| `target/release` (intermediates) | — | ~2,403.32 MiB | Reclaimable after copying `rove.exe` + `rove-desktop.exe` (9.83 MiB) |
| `target/qa` | — | 1,952.53 MiB | Reclaimable (temporary QA & interop test runs) |
| `target/packaging` | — | 69.78 MiB | Reclaimable (installer staging) |
| `target/silesia-benchmark.zip` | 1 | 65.02 MiB | Reclaimable (local benchmark archive) |
| `fuzz/target` | — | 485.20 MiB | Reclaimable (cargo-fuzz build artifacts) |
| `windows-integration/modern/target` | — | 185.65 MiB | Reclaimable (shell extension build cache) |
| `.tools/` (local Rustup, Cargo cache, Inno Setup, advisories, logs) | 21,000 | 1,323.00 MiB | Optional offline toolchain cache (keep if offline builds needed) |
| `.git` | 485 | 2.92 MiB | Required (Git history) |
| Source crates, assets, docs, scripts, tests, installer | ~110 | ~1.05 MiB | Required (public source repository) |
| `dist/` (packaged distribution) | — | ~15 MiB | Public distribution artifacts |

## Summary

- **Total development workspace before cleanup**: ~15.79 GiB (`16,170 MiB`).
- **Reclaimable build/QA/fuzz/staging caches**: ~14.43 GiB (`target/debug`, `target/release` intermediates, `target/qa`, `target/packaging`, `target/silesia-benchmark.zip`, `fuzz/target`, `windows-integration/modern/target`).
- **Public source repository size (excluding `.tools/`, `target/`, `dist/`, `fuzz/target`)**: ~4.0 MiB (including `.git`).
- **Dry-run cleanup command (requires owner approval before running)**:
  ```powershell
  Remove-Item -Recurse -Force target\debug, target\qa, target\packaging, fuzz\target, windows-integration\modern\target
  ```
