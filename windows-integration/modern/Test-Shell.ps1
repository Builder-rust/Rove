#Requires -Version 7.2
# This script creates its own files, uses no registration and runs no archive contents.
[CmdletBinding()]
param([ValidateRange(1,100)][int]$Runs=5)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
$bundle = "$root/target/modern"
if (!(Test-Path -LiteralPath "$bundle/RoveShell.dll")) {
    throw 'Run windows-integration/modern/build.ps1 first.'
}
$toolsDir = [Environment]::GetFolderPath('ProgramFilesX86')
$locator = "$toolsDir/Microsoft Visual Studio/Installer/vswhere.exe"
$vs = & $locator -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio Build Tools for C++.' }
$vc = Get-ChildItem -Path "$vs/VC/Tools/MSVC" -Directory | Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
$kit = "$toolsDir/Windows Kits/10"
$sdk = Get-ChildItem -Path "$kit/Include" -Directory -Filter '10.*' |
    Where-Object { Test-Path -LiteralPath "$kit/Lib/$($_.Name)/um/x64/shell32.lib" } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (!$sdk) { throw 'Install the x64 Windows SDK.' }
$work = (New-Item -ItemType Directory -Path "$PSScriptRoot/target/host-$(New-Guid)").FullName
$destination = (New-Item -ItemType Directory -Path "$root/target/shell-probe" -Force).FullName
Push-Location -LiteralPath $work
try {
    $arguments = @(
        '/nologo', '/std:c++17', '/EHsc', '/O2', '/W4', '/utf-8', '/MT', '/DUNICODE', '/D_UNICODE',
        "/I$($vc.FullName)/include", "/I$($sdk.FullName)/shared", "/I$($sdk.FullName)/um",
        "/I$($sdk.FullName)/ucrt", "/I$($sdk.FullName)/winrt", "$PSScriptRoot/tests/sdk-host.cpp",
        '/Fe:probe.exe', '/link', "/LIBPATH:$($vc.FullName)/lib/x64",
        "/LIBPATH:$kit/Lib/$($sdk.Name)/um/x64", "/LIBPATH:$kit/Lib/$($sdk.Name)/ucrt/x64",
        'ole32.lib', 'shell32.lib', 'user32.lib', 'psapi.lib', 'uuid.lib'
    )
    & "$($vc.FullName)/bin/Hostx64/x64/cl.exe" @arguments
    if ($LASTEXITCODE) { throw 'SDK client compilation failed.' }

    Copy-Item -LiteralPath "$bundle/RoveShell.dll" -Destination $work
    $imports = & "$($vc.FullName)/bin/Hostx64/x64/dumpbin.exe" /dependents ./RoveShell.dll
    if ($LASTEXITCODE -or $imports -match '(vcruntime|msvcp|concrt|vcomp)\d+.*\.dll') {
        throw 'The DLL could depend on a separately installed Visual C++ runtime.'
    }
    Copy-Item -LiteralPath ./probe.exe -Destination ./rove-desktop.exe
    [void](New-Item -ItemType File -Path 'isolated-test','plain.txt','résumé & docs 東京.TAR.Zst')
    [void](New-Item -ItemType Directory -Path 'Directory','folder.zip')
    Compress-Archive -LiteralPath ./plain.txt -DestinationPath ./real.zip
    $hash = (Get-FileHash -LiteralPath ./RoveShell.dll -Algorithm SHA256).Hash.ToLowerInvariant()
    $size = (Get-Item -LiteralPath ./RoveShell.dll).Length
    $data = foreach ($trial in 1..$Runs) {
        $mode = if ($trial -eq 1) { 'dispatch' } else { 'measure' }
        $result = & ./probe.exe $mode
        if ($LASTEXITCODE) { throw "Windows SDK COM host trial $trial failed." }
        $record = ConvertFrom-Json $result -AsHashtable
        if ($trial -eq 1 -and $record.dispatches -ne 9) { throw 'Dispatch check failed.' }
        $record.trial = $trial
        $record.dllLoadWorkingSetDelta = $record.loadedWorkingSet - $record.baseWorkingSet
        $record.dllLoadPrivateDelta = $record.loadedPrivate - $record.basePrivate
        $record.workingSetDelta = $record.firstWorkingSet - $record.baseWorkingSet
        $record.privateDelta = $record.firstPrivate - $record.basePrivate
        $record.dllBytes = $size
        $record.dllSha256 = $hash
        $record.windows = [Environment]::OSVersion.Version.ToString()
        $record.sdk = $sdk.Name
        $record.compiler = $vc.Name
        $record.host = 'isolated x64 STA process, direct DLL calls'
        [pscustomobject]$record
    }
    ConvertTo-Json -InputObject @($data) -Depth 4 | Set-Content -LiteralPath "$destination/measurements.json" -Encoding utf8NoBOM
    $data | Export-Csv -LiteralPath "$destination/measurements.csv" -Encoding utf8NoBOM
    $data | Format-Table trial,loadAndFirstMenuUs,meanMenuUs,workingSetDelta,privateDelta,dispatches
    Write-Host "Verified all nine Rove commands in an isolated client. Results in $destination"
} finally {
    Pop-Location
}
