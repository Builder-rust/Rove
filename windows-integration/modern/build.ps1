#Requires -Version 7.2
[CmdletBinding()]
param([switch]$ValidateFullLayout, [switch]$Offline)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$sourceHash = & "$root/installer/Get-RoveSourceHash.ps1" -Shell
$dest = (New-Item -ItemType Directory -Path "$root/target/modern" -Force).FullName
$manifest = "$PSScriptRoot/Cargo.toml"
$tool = Get-ChildItem -Path "$([Environment]::GetFolderPath('ProgramFilesX86'))\Windows Kits\10\bin\*\x64\makeappx.exe"
$packer = $tool | Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$packer) { throw 'Install a Windows 11 SDK with MakeAppx.exe and rc.exe.' }
$target = "$PSScriptRoot/target"
# The OS surrogate must be able to load the DLL on clean Windows installations.
# Link the CRT into this cdylib without changing the caller's environment.
$cargoArgs = @('rustc','--lib','--target-dir',$target,'--manifest-path',$manifest,'--target',
    'x86_64-pc-windows-msvc','--release','--locked')
if ($Offline) { $cargoArgs += '--offline' }
cargo @cargoArgs -- -C target-feature=+crt-static "--remap-path-prefix=$root=/rove"
if ($LASTEXITCODE) { throw 'Rove shell build failed.' }
& "$PSScriptRoot/inventory.ps1" -Check
Copy-Item -LiteralPath "$root/LICENSE" -Destination $dest
Copy-Item -LiteralPath "$target/x86_64-pc-windows-msvc/release/rove_shell.dll" -Destination "$dest/RoveShell.dll"
$inputs = (New-Item -ItemType Directory -Path "$target/msix-$(New-Guid)").FullName
Copy-Item -LiteralPath "$PSScriptRoot/AppxManifest.xml" -Destination $inputs
Copy-Item -LiteralPath "$root/assets/Rove.png" -Destination $inputs
Copy-Item -LiteralPath "$root/assets/Rove.png" -Destination $dest
# MakeAppx /nv is the documented option for references outside a sparse MSIX.
& $packer.FullName pack /o /nv /d $inputs /p "$dest/RoveShell.msix"
if ($LASTEXITCODE) { throw 'Identity package build failed.' }
if ($ValidateFullLayout) {
    # A separate disposable build asks the SDK to validate every reference,
    # including the files provided by the external installation in production.
    Copy-Item -LiteralPath "$dest/RoveShell.dll","$root/target/release/rove-desktop.exe" -Destination $inputs
    # Check the actual embedded application identity. MakeAppx only checks that
    # the EXE exists. A stale desktop build can otherwise pass packaging.
    $embedded = "$target/desktop-identity.manifest"
    & "$($packer.Directory.FullName)/mt.exe" -nologo "-inputresource:$inputs/rove-desktop.exe;#1" "-out:$embedded"
    if ($LASTEXITCODE) { throw 'Unable to read the desktop application manifest.' }
    [xml]$assembly = Get-Content -Raw -LiteralPath $embedded
    [xml]$package = Get-Content -Raw -LiteralPath "$inputs/AppxManifest.xml"
    $app = $assembly.assembly.msix
    if ($app.packageName -cne $package.Package.Identity.Name -or
        $app.publisher -cne $package.Package.Identity.Publisher -or
        $app.applicationId -cne $package.Package.Applications.Application.Id) {
        throw 'The desktop identity does not match the Explorer command package.'
    }
    & $packer.FullName pack /o /d $inputs /p "$target/full-layout-validation.msix"
    if ($LASTEXITCODE) { throw 'Identity manifest validation failed.' }
}
foreach ($file in 'Manage-RoveShell.ps1','README.md','THIRD_PARTY_NOTICES.md','sbom.cdx.json') {
    Copy-Item -LiteralPath "$PSScriptRoot/$file" -Destination $dest
}
if ($sourceHash -cne (& "$root/installer/Get-RoveSourceHash.ps1" -Shell)) {
    throw 'Shell sources changed during the build.'
}
$files = [ordered]@{}
foreach ($file in 'RoveShell.dll','RoveShell.msix','Manage-RoveShell.ps1','README.md','Rove.png',
    'THIRD_PARTY_NOTICES.md','sbom.cdx.json','LICENSE') {
    $files[$file] = (Get-FileHash -LiteralPath "$dest/$file").Hash.ToLowerInvariant()
}
[ordered]@{sourceSha256 = $sourceHash; files = $files} | ConvertTo-Json -Depth 4 |
    Set-Content -LiteralPath "$dest/rove-shell-build.json" -Encoding utf8NoBOM
Write-Host "Unsigned x64 shell bundle staged at $dest"


