#Requires -Version 7.2
[CmdletBinding()]
param(
    [switch] $RequireInstalled,
    [switch] $RequireUnprivileged,
    [switch] $RequireShell,
    [string] $ExpectedVersion
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = [IO.Path]::GetFullPath("$PSScriptRoot/..")
$desktop = "$root/target/release/rove-desktop.exe"
$cli = "$root/target/release/rove.exe"
$manifest = "$root/target/release/rove-build.json"
if ($RequireUnprivileged) {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Run the check without elevation.'
    }
}

foreach ($file in $desktop,$cli) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) {
        throw "Missing release artifact: $file"
    }
}
if (!(Test-Path -LiteralPath $manifest -PathType Leaf)) {
    throw "Missing build manifest: $manifest. Run the release build first."
}

$desktopHash = (Get-FileHash -LiteralPath $desktop -Algorithm SHA256).Hash.ToLowerInvariant()
$cliHash = (Get-FileHash -LiteralPath $cli -Algorithm SHA256).Hash.ToLowerInvariant()
$build = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
if ($ExpectedVersion -and $build.version -cne $ExpectedVersion) { throw 'Incorrect build version.' }
if ($build.sourceSha256 -cne (& "$PSScriptRoot/Get-RoveSourceHash.ps1")) {
    throw 'Release sources changed after the build. Run Build-RoveRelease.ps1 again.'
}
if ($build.desktopSha256 -cne $desktopHash) {
    throw "Desktop executable changed after the build manifest was written."
}
if ($build.cliSha256 -cne $cliHash) {
    throw "CLI executable changed after the build manifest was written."
}
if ($RequireShell) {
    $shell = "$root/target/modern"
    $receipt = Get-Content -LiteralPath "$shell/rove-shell-build.json" -Raw | ConvertFrom-Json -AsHashtable
    if ($receipt.sourceSha256 -cne (& "$PSScriptRoot/Get-RoveSourceHash.ps1" -Shell)) {
        throw 'Shell sources changed after the build. Run windows-integration/modern/build.ps1 again.'
    }
    foreach ($name in 'RoveShell.dll','RoveShell.msix','Manage-RoveShell.ps1','README.md','Rove.png',
        'THIRD_PARTY_NOTICES.md','sbom.cdx.json','LICENSE') {
        if ($receipt.files[$name] -cne (Get-FileHash -LiteralPath "$shell/$name").Hash.ToLowerInvariant()) {
            throw "Shell artifact changed after the build: $name"
        }
    }
}

if ($RequireInstalled) {
    $installed = "$env:LOCALAPPDATA\Programs\Rove\rove-desktop.exe"
    if (!(Test-Path -LiteralPath $installed -PathType Leaf)) {
        throw "Rove is not installed at $installed"
    }
    $running = @(Get-Process rove-desktop -ErrorAction SilentlyContinue)
    if ($running.Count) {
        throw "Stop every running rove-desktop process before installing or verifying the upgraded executable."
    }
    $installedHash = (Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($installedHash -cne $desktopHash) {
        throw "Installed desktop differs from the verified release executable.`nRelease=$desktopHash`nInstalled=$installedHash"
    }
}

[PSCustomObject]@{
    desktop = $desktop
    desktopSha256 = $desktopHash
    cli = $cli
    cliSha256 = $cliHash
    manifest = $manifest
} | Format-List
