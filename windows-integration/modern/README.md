# Rove for the Windows 11 Explorer menu

The modern flyout is a native x64 Rust COM extension for Windows 11. The separate desktop application does all compression, extraction, prompting and testing. The DLL only reads the current selection, provides local icon resources and launches the installed application next to the DLL. It does not parse an archive, query the network, load user-controlled programs or run a resident service.

**Unsigned developer preview.** This MSIX supplies package identity for the installed app. It cannot be registered without trusted code signing. The unsigned installer includes an optional classic submenu under **Show more options**. No changes to Windows certificate stores or security settings are required for that classic submenu.

## Supported selections

Right-click one local item in Explorer. Select a supported archive for **Open with Rove**, **Extract files…**, **Extract Here**, **Extract to “name”** and **Test archive**. Files and folders also offer **Compress to ZIP**, **Compress to 7z** and **Advanced compression…**. ZIP, 7z, TAR, TAR.ZST, GZIP, XZ and LZ4 use the same suffixes as the desktop application. Select multiple items in the application itself. Shell operations use the desktop app's no-overwrite policy.

## How it works

The identity in AppxManifest.xml matches the desktop executable's side-by-side manifest. The MSIX declares windows.fileExplorerContextMenus for files and directories and windows.comServer for the STA surrogate. Windows creates an IExplorerCommand root and calls EnumSubCommands to enumerate the eight actions. The package contains the manifest and logo. The application and RoveShell.dll live in the external installation directory.

Microsoft documents [Explorer command integration](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer) and [package identity for external installations](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps).

## Build and validate

Use PowerShell 7, Rust x64 MSVC, Visual C++ Build Tools and the Windows 11 SDK. From the repository root run

~~~powershell
. ./dev.ps1
cargo build --locked --release -p archive-gui
./windows-integration/modern/build.ps1 -ValidateFullLayout
./windows-integration/modern/Test-Shell.ps1
~~~

The outputs are in target/modern. Normal packaging uses the SDK's documented /nv switch for externally supplied files. The validation pass also stages a complete package with the real desktop executable and DLL, verifies its embedded identity and runs the SDK's reference checks. Only distribute the sparse MSIX from target/modern. The DLL links the C runtime statically to support a clean Windows installation.

Test-Shell.ps1 compiles a small C++ client against the Windows SDK's IExplorerCommand interfaces. It loads the Rust DLL without registering anything and checks COM lifetime, command visibility, icons and dispatch. A separate copy of the test client stands in for the desktop application. All eight invocations must pass the exact verb and full path of a synthetic Unicode filename. A directory named folder.zip must only offer compression. The test checks for a separate Visual C++ runtime dependency.

The script writes CSV and JSON to target/shell-probe. Each trial starts a fresh process and prepares a real shell selection before measuring the baseline. Byte counters record the host before DLL load, immediately after load, after rendering the first menu's metadata and after 250 further enumerations. The first working set and private commit deltas include Windows shell services activated by the extension. The two DLL load deltas stop before COM activation. Peak counters apply to the entire host through the last timed enumeration. The dispatch check runs after timing. Timings include SDK calls and validation of the returned labels. No cache is flushed. First-use delays remain visible in the raw results. This test excludes Explorer, surrogate startup, RPC, on-screen rendering and desktop application costs. Measure those separately on a clean PC with a signed package.

The project uses its own locked Cargo workspace. Run inventory.ps1 when updating the two Windows binding crates and review THIRD_PARTY_NOTICES.md and sbom.cdx.json. The bindings use the MIT option. The extension code uses the repository MIT license. To check this separate dependency graph with cargo-audit, run the following from the repository root.

~~~powershell
cargo audit --file windows-integration/modern/Cargo.lock
~~~

## Signed release procedure

A maintainer must obtain a code-signing certificate already trusted by the target machine. Its subject must match the publisher exactly in the identity package, the executable's application manifest and Manage-RoveShell.ps1. The current project value is **CN=Rove Contributors**. Update these together and rebuild before signing if using a different publisher. Increment package version on upgrades.

Sign the application, DLL and sparse MSIX using SignTool with SHA-256 and a trusted timestamp service. Authenticode-sign the staged Manage-RoveShell.ps1 too. Preserve the signed files. Rebuilding replaces them with unsigned copies. Use the signed installer build path to enable the optional modern menu. Windows checks trust for the current user when registering the package.

For controlled tests on a clean Windows 11 x64 VM, install the desktop build and stage RoveShell.dll, RoveShell.msix, Rove.png and Manage-RoveShell.ps1 alongside rove-desktop.exe. Use 64-bit Windows PowerShell under the target account. Run the first command to verify identity, required files, signature and trust. Only use the registration command when explicitly installing the extension.

~~~powershell
./Manage-RoveShell.ps1 -Action Check
./Manage-RoveShell.ps1 -Action Register
~~~

After registration, reopen Explorer. If necessary sign out and back in. Verify all eight actions on a test ZIP, the compression-only commands on a text file and a directory, and that closing Rove leaves no Rove program active. Uninstall through the installer. For a manual test registration, remove the identity with the matching script before removing its files.

~~~powershell
./Manage-RoveShell.ps1 -Action Unregister
~~~

Registration is per user. The script never changes default file handlers, imports a certificate, enables developer mode or suppresses the Windows trust check.
