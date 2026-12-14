# Rove v0.1.0-beta.1 Release Notes

**Powerful compression. Minimal footprint.**

Rove `0.1.0-beta.1` is an unsigned public beta for Windows x64, built in Rust with a native Win32 desktop UI and a shared command-line engine.

## Highlights

- **Supported Formats**: Create, list, test, and extract `.zip` (Store, DEFLATE, AES-256, ZIP64, split `.zip.001` sets), `.7z` (LZMA2, solid, AES-256 + optional header encryption, multipart `.7z.001`), `.rar` (RAR5 creation, extraction, testing, and in-place rename/delete/comment via `rar-rs` `0.22.0`), `.tar`, `.tar.zst`, `.gz`, `.xz`, and `.lz4`.
- **Native Win32 Desktop (`rove-desktop.exe`)**: Light and dark themes, six archive creation tabs, virtual archive browser with search and column sorting, archive conversion, ZIP size estimation, and configurable memory/thread budgets.
- **CLI (`rove.exe`)**: `create`, `extract`, `list`, `test`, and `modify` subcommands with cooperative Ctrl+C cancellation and private password prompts.
- **Safety & Hardening**: Path traversal and Zip Slip rejection, Windows reserved device-name and alternate data stream filtering, reparse-point/junction checks, staged no-clobber extraction, and configurable extraction size limits (`64 GiB` default).
- **Distribution**: Per-user Inno Setup installer (`RoveSetup-x64.exe`), portable archive (`Rove-Portable-Windows-x64.zip`), SHA-256 manifest (`SHA256SUMS.txt`), CycloneDX SBOM (`SBOM.json`), and `THIRD_PARTY_NOTICES.md`.

## Unsigned Beta Notice

This release is **unsigned**. Windows SmartScreen or Defender may display an unknown-publisher warning. Verify `SHA256SUMS.txt` from a trusted source and keep Windows security protections enabled.
