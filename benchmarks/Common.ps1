#Requires -Version 7.2
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function New-RunDirectory {
    $base = Join-Path $PSScriptRoot '../target/qa'
    [IO.Directory]::CreateDirectory((Join-Path $base ([guid]::NewGuid().ToString('N')))).FullName
}

function Invoke-Archiver {
    param(
        [string]$Exe, [string[]]$Arguments, [string]$WorkingDirectory,
        [switch]$ExpectFailure
    )
    $process = [Diagnostics.Process]::new()
    $info = $process.StartInfo
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WorkingDirectory = $WorkingDirectory
    $info.FileName = $Exe
    foreach ($argument in $Arguments) { $info.ArgumentList.Add($argument) }
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.RedirectStandardInput = $true
    $workingSet = $null
    $private = $null
    $samples = 0
    $timer = [Diagnostics.Stopwatch]::StartNew()
    try {
        [void]$process.Start()
        $process.StandardInput.Close()
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        while (-not $process.WaitForExit(10)) {
            if ($timer.Elapsed.TotalMinutes -gt 15) {
                $process.Kill($true)
                throw "Timeout running $Exe"
            }
            try {
                $process.Refresh()
                $ws = $process.PeakWorkingSet64
                $commit = $process.PrivateMemorySize64
                if ($ws -gt $workingSet) { $workingSet = $ws }
                if ($commit -gt $private) { $private = $commit }
                $samples++
            } catch [InvalidOperationException] {
                # The process can exit between the wait and the counter read.
                if (-not $process.HasExited) { throw }
            }
        }
        $timer.Stop()
        $out = $stdout.GetAwaiter().GetResult()
        $err = $stderr.GetAwaiter().GetResult()
        if (($process.ExitCode -ne 0) -ne [bool]$ExpectFailure) {
            throw "$Exe $Arguments returned $($process.ExitCode)`n$out`n$err"
        }
        $cpu = $process.TotalProcessorTime.TotalMilliseconds
        [pscustomobject]@{
            Output = $out
            Diagnostics = $err
            WallMs = [math]::Round($timer.Elapsed.TotalMilliseconds, 3)
            CpuMs = $cpu
            CpuPercentOfMachine = [math]::Round(100 * $cpu / $timer.Elapsed.TotalMilliseconds / [Environment]::ProcessorCount, 2)
            PeakWorkingSetObserved = $workingSet
            PeakPrivateObserved = $private
            Samples = $samples
        }
    } finally {
        $process.Dispose()
    }
}

function Get-TreeHashes([string]$Directory) {
    if (-not [IO.Directory]::Exists($Directory)) { throw "Missing directory $Directory" }
    Get-ChildItem -LiteralPath $Directory -Recurse -Force -File | ForEach-Object {
        $name = [IO.Path]::GetRelativePath($Directory, $_.FullName)
        "$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash) $name"
    } | Sort-Object -CaseSensitive
}

function Assert-TreeHashes([string[]]$Expected, [string]$Directory) {
    $actual = @(Get-TreeHashes $Directory)
    if (($Expected -join "`n") -cne ($actual -join "`n")) {
        throw "SHA-256 or relative path mismatch in $Directory"
    }
}
