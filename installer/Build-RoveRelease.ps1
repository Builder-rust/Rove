#Requires -Version 7.2
[CmdletBinding()]
param([switch] $Offline)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath("$PSScriptRoot/..")
$existingFlags = $env:CARGO_ENCODED_RUSTFLAGS
$existingTargetDir = $env:CARGO_TARGET_DIR
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
$rustHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$HOME\.rustup" }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$root/=/rove/"
    "--remap-path-prefix=$cargoHome=/cargo"
    "--remap-path-prefix=$rustHome=/toolchain"
) -join [char]31
$env:CARGO_TARGET_DIR = "$root/target"
Push-Location -LiteralPath $root
try {
    $sourceHash = & "$PSScriptRoot/Get-RoveSourceHash.ps1"
    $arguments = @('build','--release','--locked','-p','archive-cli','-p','archive-gui')
    if ($Offline) { $arguments += '--offline' }
    & cargo @arguments
    if ($LASTEXITCODE) { throw "Release build failed ($LASTEXITCODE)." }
    if (($(& "$PSScriptRoot/Get-RoveSourceHash.ps1")) -cne $sourceHash) {
        throw 'Sources changed during the build. Rebuild before packaging.'
    }
    $cli = "$root/target/release/rove.exe"
    $desktop = "$root/target/release/rove-desktop.exe"
    $label = & $cli --version
    if ($LASTEXITCODE -or $label -cnotmatch '^rove (\S+)$') { throw 'Unable to read the built CLI version.' }
    $version = $Matches[1]
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($desktop).ProductVersion -cne $version) {
        throw 'Desktop and CLI versions differ.'
    }
    [ordered]@{
        version = $version
        sourceSha256 = $sourceHash
        desktopExecutable = 'rove-desktop.exe'
        desktopSha256 = (Get-FileHash -LiteralPath $desktop).Hash.ToLowerInvariant()
        cliExecutable = 'rove.exe'
        cliSha256 = (Get-FileHash -LiteralPath $cli).Hash.ToLowerInvariant()
        rustc = (& rustc --version)
    } | ConvertTo-Json | Set-Content -LiteralPath "$root/target/release/rove-build.json" -Encoding utf8NoBOM
} finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS = $existingFlags
    $env:CARGO_TARGET_DIR = $existingTargetDir
}
