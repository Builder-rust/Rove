#Requires -Version 7.2
# Use Windows Package Manager on hosted CI, not a downloaded bootstrapping script.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Use this bootstrap in a disposable Windows CI job. See installer/README.md for local builds.'
}

if (!(Test-Path -LiteralPath "$env:LOCALAPPDATA/Programs/Inno Setup 7/ISCC.exe")) {
    $manager = Get-Command winget.exe -ErrorAction Stop
    & $manager.Source install --exact --id JRSoftware.InnoSetup.7 --version 7.1.1 --architecture x64 --scope user --source winget --silent --disable-interactivity --accept-source-agreements --accept-package-agreements
    if ($LASTEXITCODE) { throw "WinGet installation failed with code $LASTEXITCODE." }
}
& "$PSScriptRoot/Get-Compiler.ps1"
