# Rove v0.1.0-beta.1 Known Issues & Limitations

- **Unsigned Executables & Installer**: `rove.exe`, `rove-desktop.exe`, and `RoveSetup-x64.exe` are unsigned. Windows SmartScreen may warn on first run.
- **Modern Windows 11 Context Menu**: `RoveShell.msix` requires a trusted code-signing certificate for installation and is omitted from the unsigned beta installer. The classic Explorer submenu (`Show more options` on Windows 11) is available as an opt-in installer task.
- **In-Place Editing Scope**: Supported and tested for ZIP and RAR (delete, rename, comment). Not supported for 7z, TAR, or single-file stream formats (`.gz`, `.xz`, `.lz4`).
- **Format Limitations**:
  - Single-file stream formats (`.gz`, `.xz`, `.lz4`) hold one file only; legacy LZ4 streams and some PAX extensions are unsupported.
  - Recovery records, RAR 1.3/1.4 editing, SFX creation, and restoration of symlinks/ACLs/original timestamps are not included in `0.1.0-beta.1`.
  - ZIP filename encryption is not part of the WinZip AES-256 specification; filenames remain visible in encrypted ZIPs (use 7z or RAR5 with header encryption to hide filenames).
- **No Automatic Updater**: `0.1.0-beta.1` runs completely offline with no background update service. Check releases manually.
- **First-Launch Variance**: Warm desktop startup median is 115 ms, but cold/first-launch times up to 2.65 s were observed on the reference host.
