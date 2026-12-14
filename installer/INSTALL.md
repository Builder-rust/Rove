# Rove for Windows x64

**Unsigned developer preview.** Only use release files from a source you trust. Windows may warn about an unknown publisher. Keep Windows security protections enabled.

## Verify the download

In PowerShell, open the folder containing the downloaded files and run

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\RoveSetup-x64.exe
Get-FileHash -Algorithm SHA256 -LiteralPath .\Rove-Portable-Windows-x64.zip
```

Use the command for your download. Compare all 64 hexadecimal characters with the matching entry in a trusted copy of `SHA256SUMS.txt`. Stop if they differ. A matching hash confirms identical bytes. An unsigned checksum cannot authenticate the publisher.

## Install for your account

1. Close any open Rove windows. Run `RoveSetup-x64.exe` on 64-bit Windows 10 or 11.
2. Keep the suggested location, `%LOCALAPPDATA%\Programs\Rove`, or select a new empty folder. To update Rove, keep the existing installation folder.
3. Choose the optional desktop shortcut, **Open with** registration and classic Explorer menu. These options are off on a fresh install. Choose **Install**.
4. Open **Rove** from Start. In Windows 11, use **Show more options** to reach the classic Rove menu. The modern menu requires a trusted signed identity package and is unavailable in this preview.

Open with registers ZIP, 7z, TAR, GZIP, XZ and LZ4. Open TAR.ZST directly in Rove. Setup preserves your default app choices. To change one yourself, use **Settings → Apps → Default apps**.

The command-line tool is installed alongside the desktop app. To try it with the default installation path, run

```powershell
& "$env:LOCALAPPDATA\Programs\Rove\rove.exe" --help
```

Setup does not change PATH or install a background service. See `README.md` for archive operations and format limits.

## Portable use

Extract the portable ZIP into a new folder. Open `rove-desktop.exe` or run `.\rove.exe --help` in that folder. Keep the included notices and license with the files. The portable package creates no shortcuts or menu registrations. Close Rove before moving or deleting its folder. Save your archives outside this folder.

## Change or remove Rove

Run the installer again to change Explorer options or add or remove the desktop shortcut. To uninstall, close Rove and choose **Settings → Apps → Installed apps → Rove → Uninstall**. On Windows 10, use **Apps & features**. The uninstaller removes installed files, shortcuts and Rove's registrations. It leaves user-created files alone.

Rove's original source is MIT licensed. Dependency notices, an inventory and an audit snapshot are included. The Windows installer was built with [Inno Setup](https://jrsoftware.org/). The installed copy includes its license in `InnoSetup-LICENSE.txt`.
