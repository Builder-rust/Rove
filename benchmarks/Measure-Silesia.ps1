#Requires -Version 7.2
param(
    [string]$Rove = "$PSScriptRoot/../target/release/rove.exe",
    [string]$SevenZip = "$env:ProgramFiles/7-Zip/7z.exe",
    [string]$SilesiaZip = "$PSScriptRoot/../target/qa/lab/silesia.zip",
    [switch]$Download,
    [ValidateSet('zip','7z','tar.zst')][string[]]$Formats = @('zip','7z'),
    [string]$Zstd,
    [ValidateRange(2,20)][int]$Runs = 3
)
. "$PSScriptRoot/Common.ps1"
$work = New-RunDirectory
Write-Host "Run files $work"
$url = 'https://sun.aei.polsl.pl/~sdeor/corpus/silesia.zip'
$sha = '0626E25F45C0FFB5DC801F13B7C82A3B75743BA07E3A71835A41E3D9F63C77AF'
if ($Download) {
    $SilesiaZip = "$work/silesia.zip"
    Invoke-WebRequest -Uri $url -OutFile $SilesiaZip -ConnectionTimeoutSeconds 60
}
if ((Get-FileHash -LiteralPath $SilesiaZip -Algorithm SHA256).Hash -ne $sha) {
    throw 'Unexpected Silesia ZIP digest'
}
# The author's published file IDs supplement the ZIP SHA-256 above.
$ids = @{
    'dickens' = '88334708559f6db57d79096bc0aca07e'
    'mozilla' = 'c7789a2097f1ff944b0c737430a339b3'
    'mr' = '38e623e3093b7bf2003ca4b1bbc19927'
    'nci' = '31f85bc8706f3c921104e7c169e2e2e1'
    'ooffice' = '573c4ae915e36631d8f2dcffb9b9b66d'
    'osdb' = 'e734b0c48e6a982adfb5802da3032ecd'
    'reymont' = 'd8f54d78105079775f32d76dc55fc671'
    'samba' = '154eaea7ea70e89f6339ff0abf4112ca'
    'sao' = '79e95a22e18cd82b7e42bf91b380d30b'
    'webster' = '474931ad907ac27bf962c75ded46c069'
    'xml' = '9b09c0c80104adb8aae910b7d7db003e'
    'x-ray' = '9baec32ad14ec3eff487d254382cb91c'
}
$zip = [IO.Compression.ZipFile]::OpenRead((Get-Item -LiteralPath $SilesiaZip).FullName)
[void][IO.Directory]::CreateDirectory("$work/full")
$inputs = @()
try {
    if ($zip.Entries.Count -ne 12 -or ($zip.Entries | Measure-Object Length -Sum).Sum -ne 211938580) {
        throw 'Unexpected Silesia contents'
    }
    foreach ($e in $zip.Entries) {
        if (!$ids.ContainsKey($e.FullName)) { throw "Unexpected entry $($e.FullName)" }
        $path = "$work/full/$($e.FullName)"
        [IO.Compression.ZipFileExtensions]::ExtractToFile($e, $path)
        if ((Get-FileHash -LiteralPath $path -Algorithm MD5).Hash -ne $ids[$e.FullName]) {
            throw "File ID mismatch in $($e.FullName)"
        }
        $inputs += [pscustomobject]@{
            Name = $e.FullName; Bytes = $e.Length
            Sha256 = (Get-FileHash -LiteralPath $path).Hash
        }
    }
} finally { $zip.Dispose() }
[void][IO.Directory]::CreateDirectory("$work/subset")
foreach ($n in 'samba','xml','osdb') { [IO.File]::Copy("$work/full/$n","$work/subset/$n") }
[IO.File]::Copy((Get-Item -LiteralPath $Rove).FullName, "$work/rove.exe")
$Rove = "$work/rove.exe"
$SevenZip = (Get-Item -LiteralPath $SevenZip).FullName
$tar = (Get-Command tar.exe).Source
if ($Zstd) { $Zstd = (Get-Item -LiteralPath $Zstd).FullName }
if ($Formats -contains 'tar.zst' -and !$Zstd) { throw 'Supply the reference zstd.exe using -Zstd' }
$hostData = [ordered]@{
    Source = $url; SourceSha256 = $sha; InputFiles = $inputs
    RoveSha256 = (Get-FileHash -LiteralPath $Rove).Hash
    RoveVersion = (Invoke-Archiver $Rove @('--version') $work).Output.Trim()
    SevenZip = (Get-Item -LiteralPath $SevenZip).VersionInfo.ProductVersion
    SevenZipSha256 = (Get-FileHash -LiteralPath $SevenZip).Hash
    Tar = (Invoke-Archiver $tar @('--version') $work).Output.Trim()
    Zstd = if ($Zstd) { (Invoke-Archiver $Zstd @('--version') $work).Output.Trim() }
    ZstdSha256 = if ($Zstd) { (Get-FileHash -LiteralPath $Zstd).Hash }
    Cpu = Get-ItemPropertyValue 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' ProcessorNameString
    LogicalProcessors = [Environment]::ProcessorCount
    RuntimeMemoryLimitBytes = [GC]::GetGCMemoryInfo().TotalAvailableMemoryBytes
    OS = [Environment]::OSVersion.VersionString
    PowerShell = $PSVersionTable.PSVersion.ToString()
    Runs = $Runs; Formats = $Formats
    Cache = 'No flush. Input hashed before measurement. Every tool gets one warmup.'
}
$hostData | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$work/metadata.json"

function Measure-Case([string]$Name, [string]$Format, [int]$Trial) {
    $dest = "$Format-$Trial-$Name"
    $archive = "$dest.$Format"
    $argsByPhase = @{}
    $programs = @{}
    if ($Name.StartsWith('7zip-')) {
        $level = $Name[-1]
        $flags = if ($Format -eq 'zip') {
            @('-mm=Deflate')
        } else {
            @('-m0=LZMA2:d=8m','-ms=on','-mf=off')
        }
        $programs.create = $programs.extract = $SevenZip
        $argsByPhase.create = @('a',"-t$Format","-mx=$level",'-mmt=1') + $flags + @($archive,$set)
        $argsByPhase.extract = @('x','-mmt=1',$archive,"-o$dest")
    } elseif ($Name -eq 'zstd-3') {
        # Time the complete two-step workflow with a temporary uncompressed TAR.
        $programs.tar = $programs.untar = $Rove
        $programs.create = $programs.extract = $Zstd
        $argsByPhase.tar = @('create',"$dest.tar",$set,'--threads','1')
        $argsByPhase.create = @('-q','-3','--single-thread',"$dest.tar",'-o',$archive)
        $argsByPhase.extract = @('-q','-d','--single-thread',$archive,'-o',"$dest-restore.tar")
        $argsByPhase.untar = @('extract',"$dest-restore.tar",$dest)
    } else {
        $programs.create = $programs.extract = $Rove
        $flags = if ($Name -eq 'rove-smart') {
            @('--mode','smart')
        } else {
            @('--mode','custom','--level',([string]$Name[-1]))
        }
        if ($Format -eq '7z') { $flags += '--solid' }
        $argsByPhase.create = @('create',$archive,$set,'--threads','1','--memory-mb','256') + $flags
        $argsByPhase.extract = @('extract',$archive,$dest)
    }
    $phases = foreach ($p in 'tar','create','extract','untar') {
        if (!$programs.ContainsKey($p)) { continue }
        $m = Invoke-Archiver $programs[$p] $argsByPhase[$p] $work
        [pscustomobject]@{
            Format=$Format; Set=$set; Tool=$Name; Run=$Trial; Phase=$p
            Arguments=($argsByPhase[$p] -join ' ')
            InputBytes=$bytes; WallMs=$m.WallMs
            MiBPerSecond=[math]::Round($bytes / 1MB * 1000 / $m.WallMs, 2)
            CpuMs=$m.CpuMs; CpuPercentOfMachine=$m.CpuPercentOfMachine
            PeakWorkingSetObserved=$m.PeakWorkingSetObserved
            PeakPrivateObserved=$m.PeakPrivateObserved; Samples=$m.Samples
        }
    }
    Assert-TreeHashes $expected "$work/$dest/$set"
    $size = (Get-Item -LiteralPath "$work/$archive").Length
    foreach ($row in $phases) {
        $row | Add-Member NoteProperty ArchiveBytes $size -PassThru
    }
}
foreach ($format in $Formats) {
    $set = if ($format -eq '7z') { 'subset' } else { 'full' }
    $cases = switch ($format) {
        'zip' { 'rove-smart','rove-1','rove-5','rove-9','7zip-1','7zip-3','7zip-5' }
        '7z' { 'rove-5','7zip-5' }
        'tar.zst' { 'rove-3','zstd-3' }
    }
    $expected = @(Get-TreeHashes "$work/$set")
    $bytes = (Get-ChildItem -LiteralPath "$work/$set" -File | Measure-Object Length -Sum).Sum
    foreach ($trial in 0..$Runs) {
        foreach ($i in 0..($cases.Count - 1)) {
            $name = $cases[($i + $trial) % $cases.Count]
            Write-Host "Round $trial, $format, $name"
            $pair = Measure-Case $name $format $trial
            $pair | Export-Csv -Append -LiteralPath "$work/raw.csv"
        }
    }
}
Write-Host "Verified all Silesia round trips. Results saved in $work"
