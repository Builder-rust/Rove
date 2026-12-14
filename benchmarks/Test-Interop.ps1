#Requires -Version 7.2
param(
    [switch]$Zip64,
    [string]$Rove = "$PSScriptRoot/../target/release/rove.exe",
    [string]$SevenZip = "$env:ProgramFiles/7-Zip/7z.exe"
)
. "$PSScriptRoot/Common.ps1"
$Rove = (Get-Item -LiteralPath $Rove).FullName
$work = New-RunDirectory
Write-Host "Fixtures $work"
$src = Join-Path $work 'fixture'
[void][IO.Directory]::CreateDirectory("$src/empty directory")
[void][IO.Directory]::CreateDirectory("$src/nested")
[IO.File]::WriteAllText("$src/nested/résumé 東京.txt", ('नमस्ते world! ' * 4097))
[IO.File]::WriteAllText("$src/empty.bin", '')
$bytes = [byte[]]::new(512KB)
[Random]::new(420).NextBytes($bytes)
[IO.File]::WriteAllBytes("$src/data.bin", $bytes)
$expected = @(Get-TreeHashes $src)
function Confirm-Output([string]$Name) {
    $dir = Join-Path $work "$Name/fixture"
    Assert-TreeHashes $expected $dir
    if (-not [IO.Directory]::Exists("$dir/empty directory")) {
        throw "Empty directory missing from $Name"
    }
}

function Test-Container([string]$Ext) {
    $archive = "rove.$Ext"
    $null = Invoke-Archiver $Rove @('create', $archive, 'fixture') $work
    $listing = Invoke-Archiver $Rove @('list', $archive) $work
    if ($listing.Output -notmatch 'data.bin') { throw "Missing listing entry in $archive" }
    $null = Invoke-Archiver $Rove @('test', $archive) $work
    $null = Invoke-Archiver $Rove @('extract', $archive, "self-$Ext") $work
    Confirm-Output "self-$Ext"
    $null = Invoke-Archiver $SevenZip @('t', $archive) $work
    $null = Invoke-Archiver $SevenZip @('x', $archive, "-oseven-$Ext", '-y') $work
    Confirm-Output "seven-$Ext"
    $null = Invoke-Archiver $SevenZip @('a', "-t$Ext", "external.$Ext", 'fixture') $work
    $null = Invoke-Archiver $Rove @('test', "external.$Ext") $work
    $null = Invoke-Archiver $Rove @('extract', "external.$Ext", "reverse-$Ext") $work
    Confirm-Output "reverse-$Ext"
    Write-Host "PASS $Ext self, external reader and external writer, SHA-256, relative paths and empty directory"
}

Test-Container 7z
$null = Invoke-Archiver $Rove @('create','solid.7z','fixture','--solid') $work
$null = Invoke-Archiver $SevenZip @('x','solid.7z','-osolid-out') $work
Confirm-Output 'solid-out'
$null = Invoke-Archiver $Rove @('test','solid.7z') $work
Write-Host 'PASS solid 7z'
Test-Container tar
Test-Container zip
Expand-Archive -LiteralPath "$work/rove.zip" -DestinationPath "$work/powershell-zip"
Confirm-Output 'powershell-zip'
Write-Host 'PASS PowerShell Expand-Archive'
$null = Invoke-Archiver $Rove @('create','rove.zip','fixture') $work -ExpectFailure
$null = Invoke-Archiver $Rove @('extract','rove.zip','self-zip') $work -ExpectFailure
Confirm-Output self-zip
$null = Invoke-Archiver $Rove @('test', 'rove.zip') $work

# Exercise malformed input without executing the extracted data.
$data = [IO.File]::ReadAllBytes("$work/rove.zip")
[IO.File]::WriteAllBytes("$work/truncated.zip", $data[0..99])
$null = Invoke-Archiver $Rove @('test','truncated.zip') $work -ExpectFailure
foreach ($entry in @('../outside.txt', '..\outside.txt', 'CON.txt', 'file.txt:stream')) {
    $name = [guid]::NewGuid().ToString('N')
    $zip = [IO.Compression.ZipFile]::Open("$work/$name.zip", 'Create')
    try {
        foreach ($member in @('valid.txt', $entry)) {
            $stream = $zip.CreateEntry($member).Open()
            try { $stream.WriteByte(65) } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    $null = Invoke-Archiver $Rove @('extract', "$name.zip", $name) $work -ExpectFailure
    if ([IO.File]::Exists("$work/outside.txt") -or [IO.Directory]::Exists("$work/$name")) {
        throw "Unsafe extraction or partial publication for $entry"
    }
}
Write-Host 'PASS ZIP no-clobber, truncation, unsafe Windows names and traversal'

$null = Invoke-Archiver $Rove @('extract','rove.zip','zero-budget','--limit-mb','0') $work -ExpectFailure
if ([IO.Directory]::Exists("$work/zero-budget")) { throw 'Budget failure left extraction output' }

# Flip one byte of an uncompressed payload while keeping the central directory intact.
$zip = [IO.Compression.ZipFile]::Open("$work/changed.zip", 'Create')
try {
    $stream = $zip.CreateEntry('known.bin', [IO.Compression.CompressionLevel]::NoCompression).Open()
    try { $stream.Write($bytes) } finally { $stream.Dispose() }
} finally { $zip.Dispose() }
$data = [IO.File]::ReadAllBytes("$work/changed.zip")
$data[4096] = $data[4096] -bxor 1
[IO.File]::WriteAllBytes("$work/changed.zip", $data)
$null = Invoke-Archiver $Rove @('test','changed.zip') $work -ExpectFailure
$null = Invoke-Archiver $Rove @('extract','changed.zip','bad-crc') $work -ExpectFailure
if ([IO.Directory]::Exists("$work/bad-crc")) { throw 'Corrupt data reached the destination' }
Write-Host 'PASS ZIP extraction limit and corrupted payload rejection'

if ($Zip64) {
    # Exercise 64-bit size fields without a 4 GiB allocation.
    $large = [IO.File]::Open("$work/large.bin", 'CreateNew', 'Write')
    try {
        $large.SetLength(4GB + 65537)
        $large.Position = 4GB
        $large.Write($bytes, 0, 65537)
    } finally { $large.Dispose() }
    $null = Invoke-Archiver $Rove @('create','large.zip','large.bin','--mode','balanced') $work
    $null = Invoke-Archiver $SevenZip @('t','large.zip') $work
    $null = Invoke-Archiver $Rove @('extract','large.zip','zip64') $work
    if ((Get-FileHash -LiteralPath "$work/large.bin").Hash -ne (Get-FileHash -LiteralPath "$work/zip64/large.bin").Hash) {
        throw 'ZIP64 hash mismatch'
    }
    Write-Host 'PASS ZIP64, 7-Zip validation and SHA-256'
}

$archive = 'rove-tar.tar.zst'
$null = Invoke-Archiver $Rove @('create', $archive, 'fixture') $work
$null = Invoke-Archiver $Rove @('list', $archive) $work
$null = Invoke-Archiver $Rove @('test', $archive) $work
$null = Invoke-Archiver $Rove @('extract', $archive, 'self-zstd') $work
Confirm-Output 'self-zstd'
$null = Invoke-Archiver $SevenZip @('x', $archive, '-ozstd-layer') $work
$null = Invoke-Archiver $SevenZip @('x', 'zstd-layer/rove-tar.tar', '-oseven-tar-zst') $work
Confirm-Output 'seven-tar-zst'
$null = Invoke-Archiver 'tar.exe' @('--zstd', '-cf', 'windows.tar.zst', 'fixture/data.bin') $work
$null = Invoke-Archiver $Rove @('extract', 'windows.tar.zst', 'reverse-zstd') $work
$hash = (Get-FileHash -LiteralPath "$src/data.bin").Hash
if ($hash -ne (Get-FileHash -LiteralPath "$work/reverse-zstd/fixture/data.bin").Hash) {
    throw 'External TAR.ZST SHA-256 mismatch'
}
Write-Host 'PASS TAR.ZST self, 7-Zip decode and Windows bsdtar encode'

foreach ($ext in 'gz','xz','lz4') {
    $archive = "data.bin.$ext"
    $null = Invoke-Archiver $Rove @('create', $archive, 'fixture/data.bin') $work
    $null = Invoke-Archiver $Rove @('list', $archive) $work
    $null = Invoke-Archiver $Rove @('test', $archive) $work
    $null = Invoke-Archiver $Rove @('extract', $archive, "self-$ext") $work
    if ($hash -ne (Get-FileHash -LiteralPath "$work/self-$ext/data.bin").Hash) {
        throw "Self $ext hash mismatch"
    }
    Write-Host "PASS $ext self, SHA-256"
    if ($ext -eq 'lz4') { continue }
    $kind = if ($ext -eq 'gz') { 'gzip' } else { 'xz' }
    $null = Invoke-Archiver $SevenZip @('x', $archive, "-oseven-$ext") $work
    if ($hash -ne (Get-FileHash -LiteralPath "$work/seven-$ext/data.bin").Hash) {
        throw "External $ext reader hash mismatch"
    }
    $null = Invoke-Archiver $SevenZip @('a', "-t$kind", "external.bin.$ext", 'fixture/data.bin') $work
    $null = Invoke-Archiver $Rove @('extract', "external.bin.$ext", "reverse-$ext") $work
    if ($hash -ne (Get-FileHash -LiteralPath "$work/reverse-$ext/external.bin").Hash) {
        throw "External $ext writer hash mismatch"
    }
    Write-Host "PASS $ext with 7-Zip as reader and writer, SHA-256"
}
