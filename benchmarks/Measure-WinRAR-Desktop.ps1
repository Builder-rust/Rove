#Requires -Version 5.1
param(
    [string]$Rove = "$PSScriptRoot/../target/release/rove-desktop.exe",
    [string]$WinRAR = "$env:ProgramFiles/WinRAR/WinRAR.exe",
    [ValidateRange(1,20)][int]$Runs = 5
)

$ErrorActionPreference = 'Stop'
$work = [IO.Directory]::CreateDirectory(
    (Join-Path "$PSScriptRoot/../target/qa" ('desktop-' + [guid]::NewGuid().ToString('N')))
).FullName
$binaries = @((Get-Item -LiteralPath $Rove), (Get-Item -LiteralPath $WinRAR))
$hashes = @($binaries | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash })
$names = @('Rove', 'WinRAR')
$prefixes = @('Rove*', '*WinRAR*')
$csv = Join-Path $work 'desktop.csv'
Write-Host "Results: $csv"

foreach ($trial in 0..$Runs) {
    foreach ($index in 0,1) {
        $i = ($trial + $index) % 2
        $exe = $binaries[$i]
        $process = [Diagnostics.Process]::new()
        $process.StartInfo.FileName = $exe.FullName
        $process.StartInfo.WorkingDirectory = $work
        $process.StartInfo.UseShellExecute = $false
        $timer = [Diagnostics.Stopwatch]::StartNew()
        try {
            [void]$process.Start()
            while ($true) {
                $process.Refresh()
                if ($process.HasExited) { throw "$($names[$i]) exited before opening a window" }
                if ($process.MainWindowHandle -ne [IntPtr]::Zero -and
                    $process.MainWindowTitle -like $prefixes[$i] -and $process.Responding) { break }
                if ($timer.Elapsed.TotalSeconds -gt 30) { throw "No responsive $($names[$i]) window within 30 seconds" }
                Start-Sleep -Milliseconds 10
            }
            $startup = $timer.Elapsed.TotalMilliseconds
            $title = $process.MainWindowTitle
            Start-Sleep -Seconds 2
            $process.Refresh()
            $startCpu = $process.TotalProcessorTime
            $timer.Restart()
            Start-Sleep -Seconds 5
            $process.Refresh()
            if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero -or -not $process.Responding) {
                throw "$($names[$i]) window disappeared or stopped responding during idle"
            }
            $cpu = ($process.TotalProcessorTime - $startCpu).TotalMilliseconds
            $timer.Stop()
            [pscustomobject]@{
                Tool=$names[$i]; Run=$trial; Sha256=$hashes[$i]; Bytes=$exe.Length
                WindowTitle=$title; StartupMs=[math]::Round($startup, 2)
                IdleWorkingSet=$process.WorkingSet64; IdlePrivateBytes=$process.PrivateMemorySize64
                PeakWorkingSet=$process.PeakWorkingSet64; IdleMs=[math]::Round($timer.Elapsed.TotalMilliseconds, 2)
                IdleCpuMs=$cpu
            } | Export-Csv -Append -NoTypeInformation -Encoding UTF8 -LiteralPath $csv
            Write-Host "$($names[$i]), round $trial, $([math]::Round($startup)) ms, $title"
        } finally {
            if (-not $process.HasExited) {
                if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(5000)) {
                    $process.Kill()
                    $process.WaitForExit()
                }
            }
            $process.Dispose()
        }
    }
}
foreach ($i in 0,1) {
    if ((Get-FileHash -LiteralPath $binaries[$i].FullName).Hash -ne $hashes[$i]) {
        throw "$($names[$i]) binary changed during the benchmark"
    }
}
