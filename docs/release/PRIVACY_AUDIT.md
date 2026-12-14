# Rove v0.1.0-beta.1 Privacy Audit

## Summary

- **Source & Assets**: Scanned all 169 files in `Rove-Public`. Zero API keys, access tokens, signing private keys, personal names, personal email addresses, Windows usernames, or private test archives are present.
- **Compiler Path Remapping**: `installer/Build-RoveRelease.ps1` passes `--remap-path-prefix` for the workspace root (`=/rove/`), `CARGO_HOME` (`=/cargo`), and `RUSTUP_HOME` (`=/toolchain`). Binary string scans of `rove.exe`, `rove-desktop.exe`, `RoveSetup-x64.exe`, and `RoveSetup-Offline-x64.exe` found zero personal usernames, emails, or local home-directory paths.
- **Public Git History**: `Rove-Public` is initialized as a fresh repository without copying the local development `.git` history, using only the approved developer alias and GitHub noreply email.
