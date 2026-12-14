#Requires -Version 7.2
param(
    [string]$Desktop = "$PSScriptRoot/../target/release/rove-desktop.exe",
    [ValidateRange(1,20)][int]$Runs = 3,
    [ValidateRange(1,120)][int]$IdleSeconds = 5
)
. "$PSScriptRoot/Common.ps1"
$exe = Get-Item -LiteralPath $Desktop
$work = New-RunDirectory
[IO.File]::Copy($exe.FullName, "$work/rove-desktop.exe")
$exe = Get-Item -LiteralPath "$work/rove-desktop.exe"
$hash = (Get-FileHash -LiteralPath $exe.FullName).Hash
Write-Host "Desktop measurements $work"
foreach ($trial in 1..$Runs) {
    $process = [Diagnostics.Process]::new()
    $process.StartInfo.FileName = $exe.FullName
    $process.StartInfo.WorkingDirectory = $work
    $process.StartInfo.UseShellExecute = $false
    $timer = [Diagnostics.Stopwatch]::StartNew()
    try {
        [void]$process.Start()
        while ($true) {
            $process.Refresh()
            if ($process.HasExited) { throw "Exited before opening window (code $($process.ExitCode))" }
            if ($process.MainWindowHandle -ne [IntPtr]::Zero -and $process.MainWindowTitle -like 'Rove*' -and $process.Responding) { break }
            if ($timer.Elapsed.TotalSeconds -gt 30) { throw 'No visible main window within 30 seconds' }
            [Threading.Thread]::Sleep(10)
        }
        $startupMs = $timer.Elapsed.TotalMilliseconds
        $title = $process.MainWindowTitle
        [Threading.Thread]::Sleep(2000)
        $process.Refresh()
        $cpuStart = $process.TotalProcessorTime
        $timer.Restart()
        [Threading.Thread]::Sleep($IdleSeconds * 1000)
        $process.Refresh()
        if ($process.HasExited -or $process.MainWindowHandle -eq [IntPtr]::Zero -or -not $process.Responding) { throw 'Main window disappeared during idle sample' }
        $cpu = ($process.TotalProcessorTime - $cpuStart).TotalMilliseconds
        $timer.Stop()
        $row = [pscustomobject]@{
            Run=$trial; Sha256=$hash; Bytes=$exe.Length; WindowTitle=$title
            VisibleWindowMs=[math]::Round($startupMs, 2)
            IdleWorkingSet=$process.WorkingSet64
            IdlePrivateBytes=$process.PrivateMemorySize64
            PeakWorkingSet=$process.PeakWorkingSet64
            IdleMs=[math]::Round($timer.Elapsed.TotalMilliseconds, 2)
            IdleCpuMs=$cpu
            IdleCpuPercentOfMachine=[math]::Round(100 * $cpu / $timer.Elapsed.TotalMilliseconds / [Environment]::ProcessorCount, 3)
        }
        $row | Export-Csv -Append -LiteralPath "$work/desktop.csv"
        $row
    } finally {
        if (-not $process.HasExited) {
            if (-not $process.CloseMainWindow() -or -not $process.WaitForExit(5000)) {
                Write-Warning "Could not close the app normally. PID $($process.Id) may still be open."
            }
        }
        $process.Dispose()
    }
}
