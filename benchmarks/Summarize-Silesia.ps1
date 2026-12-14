#Requires -Version 7.2
param([Parameter(Mandatory)][string]$Raw)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
function Get-Median([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $mid = [int][math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2) { return $sorted[$mid] }
    return ($sorted[$mid] + $sorted[$mid - 1]) / 2
}
function Get-MaxCounter([object[]]$Group, [string]$Property) {
    $values = @($Group | Where-Object { $_.$Property -ne '' } | ForEach-Object { [long]$_.$Property })
    if ($values) { return ($values | Measure-Object -Maximum).Maximum }
}
# Sum consecutive CLI phases within each trial first. Exclude round zero.
$rows = Import-Csv -LiteralPath $Raw | Where-Object { [int]$_.Run -gt 0 }
foreach ($g in $rows | Group-Object Format,Set,Tool) {
    $one = $g.Group[0]
    if (@($g.Group.ArchiveBytes | Select-Object -Unique).Count -ne 1) {
        throw "Variable size in $($g.Name). Inspect raw results before aggregating."
    }
    $trials = @($g.Group | Group-Object Run)
    if ($trials.Count -lt 2) { throw "Insufficient runs in $($g.Name)" }
    foreach ($operation in 'create','extract') {
        $phases = if ($operation -eq 'create') { @('tar','create') } else { @('extract','untar') }
        $processes = @($g.Group | Where-Object { $_.Phase -in $phases })
        $measured = foreach ($trial in $trials) {
            $parts = @($trial.Group | Where-Object { $_.Phase -in $phases })
            $expected = if ($one.Tool -eq 'zstd-3') { 2 } else { 1 }
            if ($parts.Count -ne $expected -or $operation -notin $parts.Phase) {
                throw "Incomplete $operation trial in $($g.Name)"
            }
            [pscustomobject]@{
                Wall = ($parts | Measure-Object WallMs -Sum).Sum
                Cpu = ($parts | Measure-Object CpuMs -Sum).Sum
            }
        }
        $median = Get-Median $measured.Wall
        [pscustomobject]@{
            Format = $one.Format; Set = $one.Set; Tool = $one.Tool; Operation = $operation
            Trials = $trials.Count; InputBytes = $one.InputBytes; ArchiveBytes = $one.ArchiveBytes
            MedianMs = [math]::Round($median, 3)
            MinMs = ($measured | Measure-Object Wall -Minimum).Minimum
            MaxMs = ($measured | Measure-Object Wall -Maximum).Maximum
            MiBPerSecond = [math]::Round([long]$one.InputBytes / 1MB * 1000 / $median, 2)
            MedianCpuMs = Get-Median $measured.Cpu
            MaxObservedWorkingSetBytes = Get-MaxCounter $processes 'PeakWorkingSetObserved'
            MaxObservedPrivateBytes = Get-MaxCounter $processes 'PeakPrivateObserved'
        }
    }
}
