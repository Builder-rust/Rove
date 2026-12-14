#Requires -Version 7.2
param(
    [string]$Rove = "$PSScriptRoot/../target/release/rove.exe",
    [string]$SevenZip = "$env:ProgramFiles/7-Zip/7z.exe",
    [string]$WinRAR,
    [ValidateSet('smart','balanced','7zip','bsdtar')]
    [string[]]$Tools = @('smart','balanced','7zip','bsdtar'),
    [ValidateRange(2,100)][int]$Runs = 3,
    [string]$Corpus
)
. "$PSScriptRoot/Common.ps1"
$Rove = (Get-Item -LiteralPath $Rove).FullName
$work = New-RunDirectory
Write-Host "Run files $work"
# Pin one binary even if another release build completes during the run.
[IO.File]::Copy($Rove, "$work/rove.exe")
$Rove = "$work/rove.exe"
$selectedTools = $Tools
if ($WinRAR) { $selectedTools += 'winrar' }
$startup = foreach ($trial in 1..$Runs) { Invoke-Archiver $Rove @('--version') $work }
$hostData = [ordered]@{
    RoveVersion = $startup[0].Output.Trim()
    CliVersionWallMs = $startup.WallMs
    OS = [Environment]::OSVersion.VersionString
    PowerShell = $PSVersionTable.PSVersion.ToString()
    Runtime = [Environment]::Version.ToString()
    Cpu = Get-ItemPropertyValue 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' ProcessorNameString
    LogicalProcessors = [Environment]::ProcessorCount
    RuntimeMemoryLimitBytes = [GC]::GetGCMemoryInfo().TotalAvailableMemoryBytes
    RoveSha256 = (Get-FileHash -LiteralPath $Rove).Hash
    RoveBytes = (Get-Item -LiteralPath $Rove).Length
    SevenZip = (Get-Item -LiteralPath $SevenZip).VersionInfo.ProductVersion
    Tar = (Invoke-Archiver 'tar.exe' @('--version') $work).Output.Trim()
    WinRAR = if ($WinRAR) { (Get-Item -LiteralPath $WinRAR).VersionInfo.ProductVersion }
    Cache = 'No flush. Files read for hashing before timing. One unreported warmup per tool.'
    Runs = $Runs
    Tools = $selectedTools
}
$hostData | ConvertTo-Json | Set-Content -LiteralPath "$work/host.json"

function New-Workloads {
    [void][IO.Directory]::CreateDirectory("$work/logs")
    [void][IO.Directory]::CreateDirectory("$work/mixed/metadata")
    $rows = foreach ($i in 0..4095) {
        '{"device":' + $i + ',"region":"eu","value":' + (($i * 23) % 127) + ',"ok":true}'
    }
    [IO.File]::WriteAllText("$work/logs/data.jsonl", (($rows -join [char]10) + [char]10) * 64)
    foreach ($i in 0..255) {
        [IO.File]::WriteAllLines("$work/mixed/metadata/$i.csv", @('id,step,timestamp', "$i,4,2025-04-07"))
    }
    [IO.File]::Copy($Rove, "$work/mixed/rove.exe")
    $bytes = [byte[]]::new(8MB)
    [Random]::new(76).NextBytes($bytes)
    $zip = [IO.Compression.ZipFile]::Open("$work/mixed/assets.zip", 'Create')
    try {
        $entry = $zip.CreateEntry('random.bin', [IO.Compression.CompressionLevel]::NoCompression)
        $entry.LastWriteTime = [DateTimeOffset]'2025-04-07T00:00:00+00:00'
        $data = $entry.Open()
        try { $data.Write($bytes) } finally { $data.Dispose() }
    } finally { $zip.Dispose() }
    'logs'
    'mixed'
}

function Measure-Pair($Tool, $Set, $Index) {
    $out = "$Set-$Index-$Tool"
    $zip = "$out.zip"
    switch ($Tool) {
        '7zip' {
            $exe = $SevenZip
            $compress = @('a','-tzip','-mm=Deflate','-mx=5','-mmt=1',$zip,$Set)
            $extract = @('x','-mmt=1',$zip,"-o$out")
        }
        'bsdtar' {
            $exe = 'tar.exe'
            $compress = @('-acf',$zip,$Set)
            $extract = @('-xf',$zip,'-C',$out)
            [void][IO.Directory]::CreateDirectory("$work/$out")
        }
        'winrar' {
            $exe = $WinRAR
            $compress = @('a','-afzip','-m3','-mt1','-ibck','-inul',$zip,$Set)
            $extract = @('x','-mt1','-ibck','-inul',$zip,"$out\")
        }
        default {
            $exe = $Rove
            $compress = @('create',$zip,$Set,'--mode',$Tool,'--threads','1')
            $extract = @('extract',$zip,$out)
        }
    }
    $create = Invoke-Archiver $exe $compress $work
    $read = Invoke-Archiver $exe $extract $work
    Assert-TreeHashes $expected "$work/$out/$Set"
    $size = (Get-Item -LiteralPath "$work/$zip").Length
    foreach ($operation in 'create','extract') {
        $m = if ($operation -eq 'create') { $create } else { $read }
        [pscustomobject]@{
            Set=$Set; Tool=$Tool; Run=$Index; Operation=$operation
            InputBytes=$bytes; ArchiveBytes=$size; WallMs=$m.WallMs
            MiBPerSecond=[math]::Round($bytes / 1MB * 1000 / $m.WallMs, 2)
            CpuMs=$m.CpuMs; CpuPercentOfMachine=$m.CpuPercentOfMachine
            PeakWorkingSetObserved=$m.PeakWorkingSetObserved
            PeakPrivateObserved=$m.PeakPrivateObserved; Samples=$m.Samples
        }
    }
}

if ($Corpus) {
    # Use a trusted, link-free directory outside the project.
    $source = Get-Item -LiteralPath $Corpus
    if (-not $source.PSIsContainer -or $work.StartsWith($source.FullName,[StringComparison]::OrdinalIgnoreCase)) {
        throw 'Please specify a directory that does not contain the QA work area.'
    }
    if ($source.LinkType -or (Get-ChildItem -LiteralPath $Corpus -Force -Recurse -Attributes ReparsePoint)) {
        throw 'Corpus links are unsupported.'
    }
    Copy-Item -LiteralPath $Corpus -Destination "$work/corpus" -Recurse -Force
    $sets = @('corpus')
} else {
    $sets = @(New-Workloads)
}
foreach ($set in $sets) {
    $expected = @(Get-TreeHashes "$work/$set")
    $bytes = (Get-ChildItem -LiteralPath "$work/$set" -Force -File -Recurse | Measure-Object Length -Sum).Sum
    foreach ($i in 0..$Runs) {
        foreach ($j in 0..($selectedTools.Count - 1)) {
            $tool = $selectedTools[($i + $j) % $selectedTools.Count]
            Write-Host "Round $i, $set, $tool"
            $pair = Measure-Pair $tool $set $i
            if ($i -gt 0) { $pair | Export-Csv -Append -LiteralPath "$work/raw.csv" }
        }
    }
}
Write-Host "Verified all round trips. Results saved in $work"
