# Rove

**Manage archives with a native Windows app and a Rust command line.**

Rove is a free, open-source archive manager for Windows x64. Use the desktop app for everyday archive work, or use the CLI to automate it. Both use the same compression and extraction engine. Archive operations run locally.

[**Download for Windows x64**](https://github.com/Builder-rust/Rove/releases/download/v0.1.0-beta.1/Install-Rove.bat) · [Release notes and checksums](https://github.com/Builder-rust/Rove/releases/tag/v0.1.0-beta.1) · [Contribute](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE)

## Install on Windows

1. Choose **Download for Windows x64** above to get **Install-Rove.bat**.
2. Run the batch file to download and verify **RoveSetup.exe**. It saves the file in your user profile's **Downloads** folder without overwriting an existing copy. It does not open the installer or install Rove.
3. Review the verified file and decide whether to open **RoveSetup.exe** yourself. You do not need Rust or the repository's source ZIP.

If the window closes before you can read the result, open a terminal in the folder containing the batch file and run `.\Install-Rove.bat` there.

Rove v0.1.0-beta.1 is an **unsigned prerelease**. Windows may warn that the publisher is unverified. Keep Windows security protections enabled. Use only the official release page; if you require a verified publisher, wait for a publicly signed release. A matching checksum helps check file integrity but is not a publisher signature.

To compare your download against **SHA256SUMS.txt** from the same official release:

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\RoveSetup.exe
```

Compare the printed hash with the entry for the exact installer filename. Do not use the file if it differs.

## What you can do

| Task | What Rove offers |
| --- | --- |
| **Create and inspect** | Create, browse, search, test, extract, and convert supported archives. |
| **Work from Explorer** | When the optional classic Rove menu is installed, **Compress to ZIP** or **Compress to 7z** opens the Create dialog so you can review settings before writing an archive. Modern Explorer integration is separate and requires a trusted signed package. |
| **Name and protect an archive** | The **Archive name** field shows the filename. Use **Browse** to choose where it goes. For a supported format, select **Set password** on the General tab; the password is hidden unless you choose to show it. |
| **Choose a format** | Work with ZIP, 7z, RAR/RAR5, TAR, TAR.ZST, GZIP, XZ, and LZ4. Some options depend on the format. Rove supports compatible split ZIP and 7z volumes; keep all parts together for extraction. |
| **Check for updates** | The desktop update checker can check GitHub for public stable releases. It does not download or install updates automatically. A prerelease can be downloaded manually when it appears under Releases. |

For GZIP, XZ, and LZ4, pass one file. ZIP AES protects file contents, not names or other archive metadata. For more on limits and working with untrusted archives, see [Security](SECURITY.md).

## Command line

These PowerShell examples assume `rove.exe` is in the current folder and `photos` is an existing folder. Pick a new output filename and a new destination path.

```powershell
.\rove.exe create photos.zip .\photos --mode smart
.\rove.exe list photos.zip
.\rove.exe test photos.zip
.\rove.exe extract photos.zip .\restored
```

Run `.\rove.exe --help` for commands and options. For an encrypted ZIP, add `--password` to prompt without echoing the password. Do not put passwords in scripts or command lines.

## Build from source

Use Windows x64, stable Rust with the MSVC target, Visual C++ Build Tools, a Windows SDK, and PowerShell 7.

```powershell
cargo build --locked --release --workspace
cargo test --locked --release --workspace
```

The output is under `target\release`. For release packaging and provenance checks see [Contributing](CONTRIBUTING.md). Published performance notes describe their individual workloads; see the [benchmark reports](benchmarks/BENCHMARKS.md) for methods and results.

Rove's original code is [MIT licensed](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) and [dependency documentation](docs/dependencies/README.md) for bundled dependencies.
