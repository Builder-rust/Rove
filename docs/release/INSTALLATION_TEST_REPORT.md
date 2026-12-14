# Rove v0.1.0-beta.1 Installation Test Report

## Verified Installer & Distribution Checks

| Test Case | Artifact Tested | Result | Notes |
| --- | --- | --- | --- |
| Fresh offline installation | `RoveSetup-Offline-x64.exe` | **Passed** | Extracted all 7 runtime files + `uninstall.exe`; `rove.exe --version` returned `rove 0.1.0-beta.1` |
| Upgrade over existing install | `RoveSetup-Offline-x64.exe` | **Passed** | Cleanly replaced existing files via sibling staging directory |
| Online installer (local package) | `RoveSetup-x64.exe` | **Passed** | `--local-package Rove-Runtime-x64.zip` installed `rove 0.1.0-beta.1` |
| Corrupted package rejection | `RoveSetup-x64.exe` | **Passed** | Exited with code `1` (`Invalid runtime ZIP package: Could not find EOCD`), no files published |
| Zip Slip path traversal rejection | `rove-setup` unit test | **Passed** | `zip_slip_rejected_during_extract` rejected `../escape.txt` |
| Manifest & downgrade check | `rove-setup` unit test | **Passed** | `manifest_and_semver_checks` verified JSON parsing and semver ordering |
| Portable edition extraction | `Rove-Portable-Windows-x64.zip` | **Passed** | Extracted 13 entries (`10,695,354` B) in `0.046 s`; `rove.exe --version` returned `rove 0.1.0-beta.1` |
| Uninstallation | `RoveSetup-Offline-x64.exe --uninstall` | **Passed** | Removed installed files and target directory (`dir_exists=False`) |

## Out-of-Sandbox Checks Required Before Public Release

- Interactive Win32 GUI rendering (`480 × 320` dark theme window, DPI scaling, Start Menu shortcut creation, `HKCU` Uninstall/Explorer registry writes) and live HTTPS download against the final GitHub Releases URL (`https://github.com/rove-archiver/rove/releases/latest/download/rove-manifest.json` or configured endpoint) were not executed inside the AppContainer sandbox and should be verified in a normal desktop session.
