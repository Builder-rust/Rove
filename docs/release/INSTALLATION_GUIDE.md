# Rove v0.1.0-beta.1 Installation Guide

## Verify Checksums First

Before running either package, verify its SHA-256 hash in PowerShell against `SHA256SUMS.txt`:

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\RoveSetup-x64.exe
Get-FileHash -Algorithm SHA256 -LiteralPath .\Rove-Portable-Windows-x64.zip
```

Do not proceed if the hash does not match `SHA256SUMS.txt`.

## Per-User Installer (`RoveSetup-x64.exe`)

1. Close any running Rove windows.
2. Run `RoveSetup-x64.exe` on 64-bit Windows 10 or Windows 11.
3. Install to `%LOCALAPPDATA%\Programs\Rove` (default) or choose an empty folder.
4. Optionally enable the desktop shortcut, **Open with** entries (ZIP, 7z, TAR, GZIP, XZ, LZ4), or the classic Explorer submenu.
5. Launch **Rove** from the Start menu or run `"$env:LOCALAPPDATA\Programs\Rove\rove.exe" --help`.

Existing default file associations are preserved. Uninstall anytime via **Settings → Apps → Installed apps → Rove → Uninstall**.

## Portable Edition (`Rove-Portable-Windows-x64.zip`)

1. Extract `Rove-Portable-Windows-x64.zip` into a new folder.
2. Run `rove-desktop.exe` for the GUI or `.\rove.exe --help` for the CLI.
3. No background services, registry entries, or PATH modifications are created.
