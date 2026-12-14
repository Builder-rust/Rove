#Requires -Version 7.2
[CmdletBinding()]
param([switch]$Check)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath "$PSScriptRoot/../..").Path
. "$root/dev.ps1"
$data = cargo metadata --manifest-path "$PSScriptRoot/Cargo.toml" --format-version 1 --locked --offline
if ($LASTEXITCODE) { throw 'Run the shell release build to populate the Cargo cache.' }
$packages = ($data | ConvertFrom-Json).packages | Sort-Object name
$lock = Get-Content -LiteralPath "$PSScriptRoot/Cargo.lock" -Raw
$components = @()
$license = $null
$notices = @('# Rove Explorer extension notices', '',
    'This DLL uses the MIT option for both Windows bindings from [Microsoft windows-rs](https://github.com/microsoft/windows-rs).',
    'Neither the SDK test host nor a compressor ships in the DLL.', '',
    'The SBOM covers the locked Cargo dependency graph. The Windows build also links the Rust standard library and the [Microsoft C runtime](https://learn.microsoft.com/en-us/windows-hardware/drivers/develop/using-the-microsoft-c-runtime-with-user-mode-drivers-and-apps) statically.',
    'The compiler, Windows SDK and runtime retain their own terms. Rebuild after static runtime security updates.', '')
$deps = @{
    'rove-shell' = @('windows-sys')
    'windows-sys' = @('windows-link')
    'windows-link' = @()
}
if ($packages.Count -ne $deps.Count) { throw 'Review the changed dependency graph.' }
foreach ($pkg in $packages) {
    $name = $pkg.name
    if (!$deps.ContainsKey($name) -or
        (($pkg.dependencies | ForEach-Object { $_.name } | Sort-Object) -join ',') -cne ($deps[$name] -join ',')) {
        throw "Review changed dependencies of $name"
    }
    $component = [ordered]@{
        'bom-ref' = $name
        name = $name
        version = $pkg.version
        type = 'library'
        licenses = @(@{ expression = $pkg.license })
    }
    if ($pkg.source) {
        if ($pkg.repository -cne 'https://github.com/microsoft/windows-rs' -or $pkg.license -cne 'MIT OR Apache-2.0') {
            throw "Review the new provenance or license of $name"
        }
        $pattern = '(?m)^name = "' + [regex]::Escape($name) + '"\s+version = "' + [regex]::Escape($pkg.version) + '"\s+source = "registry\+https://github.com/rust-lang/crates.io-index"\s+checksum = "([a-f0-9]{64})"'
        if ($lock -cnotmatch $pattern) { throw "Missing crates.io checksum for $name" }
        $component.hashes = @([ordered]@{alg='SHA-256'; content=$Matches[1]})
        $component.purl = "pkg:cargo/$name@$($pkg.version)"
        $notices += "- [$name $($pkg.version)](https://crates.io/crates/$name/$($pkg.version))"
        $path = Join-Path (Split-Path -Parent $pkg.manifest_path) 'LICENSE-MIT'
        $body = (Get-Content -Raw -LiteralPath $path).Replace("`r", '').TrimEnd()
        if ($null -ne $license -and $license -cne $body) { throw 'Review differing MIT notices.' }
        $license = $body
    } elseif ($name -ne 'rove-shell' -or $pkg.license -ne 'MIT') { throw 'Review shell license.' }
    $components += $component
}
$notices += '', '## Microsoft MIT license', '', '~~~text', $license, '~~~'
$graph = foreach ($pkg in $packages) { [ordered]@{ref=$pkg.name; dependsOn=$deps[$pkg.name]} }
$bill = [ordered]@{
    bomFormat='CycloneDX'
    specVersion='1.5'
    version=1
    components=$components
    dependencies=$graph
}
$outputs = @{
    'THIRD_PARTY_NOTICES.md' = ($notices -join "`n")
    'sbom.cdx.json' = ($bill | ConvertTo-Json -Depth 10)
}
foreach ($entry in $outputs.GetEnumerator()) {
    $file = Join-Path $PSScriptRoot $entry.Key
    if ($Check) {
        if ((Get-Content $file -Raw).Replace("`r",'').TrimEnd() -cne $entry.Value.Replace("`r",'').TrimEnd()) {
            throw "Outdated $file. Review dependencies and rerun inventory.ps1"
        }
    } else { Set-Content -LiteralPath $file -Encoding utf8NoBOM -Value $entry.Value }
}
Write-Host 'Checked the two Windows dependencies and the extension license.'
