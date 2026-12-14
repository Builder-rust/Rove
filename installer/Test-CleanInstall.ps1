#Requires -Version 5.1
# Use only with trusted Rove artifacts. The default path only reads and verifies files.
[CmdletBinding()]
param(
    [string] $Distribution,
    [switch] $DisposableEnvironment,
    [switch] $AllowBuildTools
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:OS -ne 'Windows_NT' -or ![Environment]::Is64BitProcess) { throw 'Use x64 Windows PowerShell.' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
if (!$Distribution) { $Distribution = "$PSScriptRoot\..\dist" }

function Assert-RoveCondition([bool]$Condition, [string]$Failure) {
    if (!$Condition) { throw $Failure }
}
function Get-RoveRegistryValue([string]$Key, [string]$Name) {
    [Microsoft.Win32.Registry]::GetValue("HKEY_CURRENT_USER\$Key", $Name, $null)
}
function Test-RoveRegistryKey([string]$Key) {
    $handle = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key)
    if (!$handle) { return $false }
    $handle.Dispose()
    return $true
}
function Invoke-RoveTestProcess([string]$Program, [string]$Arguments, [switch]$ExpectFailure) {
    $process = Start-Process -FilePath $Program -ArgumentList $Arguments -WindowStyle Hidden -PassThru
    if (!$process.WaitForExit(60000)) {
        $process.Kill()
        throw "$([IO.Path]::GetFileName($Program)) did not exit within 60 seconds"
    }
    if (($process.ExitCode -ne 0) -ne [bool]$ExpectFailure) {
        throw "$Program exited with unexpected status $($process.ExitCode)"
    }
}

$setup = 'RoveSetup-x64.exe'
$portable = 'Rove-Portable-Windows-x64.zip'
$hashes = @{}
foreach ($line in (Get-Content -LiteralPath "$Distribution\SHA256SUMS.txt")) {
    if ($line -notmatch '^([0-9A-Fa-f]{64})  ([A-Za-z0-9._-]+)$') { throw 'Invalid checksum record.' }
    $hashes.Add($Matches[2], $Matches[1])
}
foreach ($artifact in $setup, $portable) {
    $digest = (Get-FileHash -LiteralPath "$Distribution\$artifact" -Algorithm SHA256).Hash
    Assert-RoveCondition ($hashes[$artifact] -eq $digest) "Checksum failed for $artifact"
}
$expected = 'rove.exe','rove-desktop.exe','Rove.ico','LICENSE','README.md','INSTALL.md','RELEASES.md','BENCHMARKS.md',
    'SECURITY.md','THIRD_PARTY_NOTICES.md','sbom.cdx.json','rustsec.json','rove-build.json'
$payload = @{}
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath "$Distribution\$portable").Path)
try {
    foreach ($member in $zip.Entries) {
        Assert-RoveCondition ($member.FullName -cin $expected) "Unexpected ZIP path $($member.FullName)"
        $stream = $member.Open()
        try { $payload.Add($member.FullName, (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash) }
        finally { $stream.Dispose() }
    }
    Assert-RoveCondition ($payload.Count -eq $expected.Count) 'Incomplete portable ZIP.'
} finally { $zip.Dispose() }
if (!$DisposableEnvironment) {
    Write-Host 'Verified package hashes and portable inventory. Installation was skipped. Use -DisposableEnvironment only in a disposable guest.'
    return
}

$tools = @(Get-Command rustc.exe,cargo.exe,cl.exe,msbuild.exe,cmake.exe,iscc.exe,git.exe -ErrorAction SilentlyContinue)
$vs = Test-Path -LiteralPath "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (!$AllowBuildTools -and ($tools.Count -or $vs)) { throw 'Use a fresh VM without developer tools.' }
$mode = if ($AllowBuildTools) { 'CI smoke only, developer tools allowed' } else { 'Clean guest, no developer tools detected' }
Write-Host "$mode. Windows $([Environment]::OSVersion.Version)"
$start = Join-Path ([Environment]::GetFolderPath('Programs')) 'Rove.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Rove.lnk'
$marker = 'Software\Rove\Installer'
$uninstall = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{821865AA-3AAF-403A-821A-3DED591420C5}_is1'
$classes = 'Software\Classes'
$extensions = '.zip','.rar','.7z','.tar','.gz','.xz','.lz4'
$registered = 'Software\RegisteredApplications'
$capabilities = 'Software\Rove\Capabilities'
$keys = @("$classes\Rove.Archive","$classes\Rove.FileCommands","$classes\Rove.FolderCommands",
    "$classes\*\shell\Rove","$classes\*\shell\Rove.ExtractHere","$classes\*\shell\Rove.ExtractFiles",
    "$classes\Directory\shell\Rove",$capabilities)
$defaults = @{}
foreach ($extension in $extensions) {
    $key = "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$extension\UserChoice"
    $defaults[$key] = Get-RoveRegistryValue $key 'ProgId'
}
function Assert-RoveDefaultsUnchanged {
    foreach ($key in $defaults.Keys) {
        Assert-RoveCondition ((Get-RoveRegistryValue $key 'ProgId') -ceq $defaults[$key]) "Changed default for $key"
    }
}
function Assert-RoveOptionsAbsent {
    Assert-RoveCondition (!(Test-Path -LiteralPath $desktop)) 'Unexpected desktop shortcut.'
    foreach ($key in $keys) {
        Assert-RoveCondition (!(Test-RoveRegistryKey $key)) "Unexpected registration at $key"
    }
    foreach ($extension in $extensions) {
        $value = Get-RoveRegistryValue "$classes\$extension\OpenWithProgids" 'Rove.Archive'
        Assert-RoveCondition ($null -eq $value) "Unexpected Open with entry for $extension"
    }
    Assert-RoveCondition ($null -eq (Get-RoveRegistryValue $registered 'Rove')) 'Unexpected RegisteredApplications value.'
    Assert-RoveDefaultsUnchanged
}
function Assert-RoveAbsent {
    Assert-RoveOptionsAbsent
    foreach ($key in $marker, $uninstall) {
        Assert-RoveCondition (!(Test-RoveRegistryKey $key)) "Unexpected installation at $key"
    }
    Assert-RoveCondition (!(Test-Path -LiteralPath $start)) 'Unexpected Start shortcut.'
    Assert-RoveCondition (!(Get-Process -Name rove,rove-desktop -ErrorAction SilentlyContinue)) 'Rove still running.'
}
Assert-RoveAbsent
$work = [IO.Directory]::CreateDirectory((Join-Path $env:TEMP ("Rove smoke " + [guid]::NewGuid()))).FullName
Write-Host "Test logs and generated fixtures in $work"
$app = "$work\Rove app $([char]0x03a9)"
$gui = "$app\rove-desktop.exe"
$cli = "$app\rove.exe"
$silent = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
$arguments = "$silent /SP- /NOCLOSEAPPLICATIONS /NORESTARTAPPLICATIONS /DIR=""$app"""
$installer = (Resolve-Path -LiteralPath "$Distribution\$setup").Path
function Install-RoveForTest([string]$TestName, [string]$Tasks) {
    Invoke-RoveTestProcess $installer "$arguments /LOG=""$work\$TestName.log"" $Tasks"
    Assert-RoveCondition ((Get-RoveRegistryValue $marker 'Path') -eq $app) 'Incorrect installation location.'
    Assert-RoveCondition (Test-RoveRegistryKey $uninstall) 'Uninstaller is not registered.'
    Assert-RoveCondition (Test-Path -LiteralPath $start) 'Missing Start shortcut.'
    foreach ($name in $payload.Keys) {
        $hash = (Get-FileHash -LiteralPath "$app\$name" -Algorithm SHA256).Hash
        Assert-RoveCondition ($hash -eq $payload[$name]) "Installed file differs from portable copy of $name"
    }
    Assert-RoveCondition (Test-Path -LiteralPath "$app\InnoSetup-LICENSE.txt") 'Inno license missing.'
    Assert-RoveDefaultsUnchanged
}

function Assert-RoveIntegration {
    Assert-RoveCondition (Test-Path -LiteralPath $desktop) 'Desktop shortcut missing.'
    foreach ($key in $keys) { Assert-RoveCondition (Test-RoveRegistryKey $key) "Missing registration at $key" }
    Assert-RoveCondition ((Get-RoveRegistryValue $registered 'Rove') -eq $capabilities) 'Missing registered application.'
    foreach ($extension in $extensions) {
        $value = Get-RoveRegistryValue "$classes\$extension\OpenWithProgids" 'Rove.Archive'
        Assert-RoveCondition ($null -ne $value) "Missing Open with entry for $extension"
        $handler = Get-RoveRegistryValue "$capabilities\FileAssociations" $extension
        Assert-RoveCondition ($handler -eq 'Rove.Archive') "Incorrect handler for $extension"
    }
    $verbs = 'open','extract','extract-here','extract-folder','test','create-zip','create-7z','advanced','convert'
    for ($i = 0; $i -lt $verbs.Count; ++$i) {
        $verb = $verbs[$i]
        $id = '{0:00}-{1}' -f ($i + 1), $verb
        $menus = @('File')
        if ($i -ge 5 -and $i -le 7) { $menus += 'Folder' }
        foreach ($menu in $menus) {
            $command = Get-RoveRegistryValue "$classes\Rove.$($menu)Commands\shell\$id\command" ''
            Assert-RoveCondition ($command -ceq """$gui"" --$verb ""%1""") "Incorrect $menu command for $verb"
        }
    }
}

# A fresh install must decline a directory containing an unrelated file.
$existing = [IO.Directory]::CreateDirectory("$work\not empty").FullName
[IO.File]::WriteAllText("$existing\rove.exe", 'preserve me')
Invoke-RoveTestProcess $installer "$silent /SP- /DIR=""$existing"" /LOG=""$work\refuse.log""" -ExpectFailure
Assert-RoveCondition ([IO.File]::ReadAllText("$existing\rove.exe") -ceq 'preserve me') 'Overwrote unrelated file.'
Assert-RoveAbsent
try {
    Install-RoveForTest 'default' ''
    Assert-RoveOptionsAbsent
    $sample = "$work\test document.txt"
    [IO.File]::WriteAllText($sample, ('Rove installer smoke test ' * 2048))
    $original = (Get-FileHash -LiteralPath $sample).Hash
    foreach ($format in 'zip','7z') {
        $archive = "$work\fixture.$format"
        Invoke-RoveTestProcess $cli "create ""$archive"" ""$sample"""
        Invoke-RoveTestProcess $cli "test ""$archive"""
        Invoke-RoveTestProcess $cli "extract ""$archive"" ""$work\cli-$format"""
        $guiInput = "$work\gui-$format.$format"
        Copy-Item -LiteralPath $archive -Destination $guiInput
        Invoke-RoveTestProcess $gui "--extract-folder ""$guiInput"""
        foreach ($client in 'cli','gui') {
            $actual = (Get-FileHash -LiteralPath "$work\$client-$format\test document.txt").Hash
            Assert-RoveCondition ($actual -eq $original) "Data mismatch in $client $format round trip."
        }
    }
    $options = '/TASKS="desktopicon,classic,associations"'
    Install-RoveForTest 'enable' $options
    Assert-RoveIntegration
    Install-RoveForTest 'disable' '/TASKS="!desktopicon,!classic,!associations"'
    Assert-RoveOptionsAbsent
    Install-RoveForTest 'reenable' $options
    Assert-RoveIntegration
    [IO.File]::WriteAllText("$app\user notes.txt", 'preserve me')
} finally {
    if ((Get-RoveRegistryValue $marker 'Path') -eq $app -and (Test-Path -LiteralPath "$app\unins000.exe")) {
        Invoke-RoveTestProcess "$app\unins000.exe" "$silent /LOG=""$work\uninstall.log"""
    }
}
Assert-RoveAbsent
$left = @(Get-ChildItem -LiteralPath $app -Force)
Assert-RoveCondition ($left.Count -eq 1 -and $left[0].Name -eq 'user notes.txt') 'Incorrect files remained after uninstall.'
Assert-RoveCondition ([IO.File]::ReadAllText("$app\user notes.txt") -ceq 'preserve me') 'Uninstall changed user data.'
[ordered]@{
    outcome = 'passed'
    mode = $mode
    windows = [Environment]::OSVersion.Version.ToString()
    timestampUtc = [DateTime]::UtcNow.ToString('o')
    setupSha256 = $hashes[$setup]
    portableSha256 = $hashes[$portable]
    checkedFiles = $payload.Count
} | ConvertTo-Json | Set-Content -LiteralPath "$work\result.json" -Encoding UTF8
Write-Host "Rove install, configuration, round trips and uninstall passed. $work\result.json"
