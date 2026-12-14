#Requires -Version 7.2
# Run after the release build. Nothing in this script installs Rove or registers a handler.
[CmdletBinding()]
param(
    [switch] $IncludeShellBundle,
    [switch] $IncludeSignedShell,
    [switch] $RequireFreshAudit,
    [string] $Distribution
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = [IO.Path]::GetFullPath("$PSScriptRoot/..")
$cli = "$root/target/release/rove.exe"
$gui = "$root/target/release/rove-desktop.exe"
$shell = "$root/target/modern"
$dist = if ($Distribution) { [IO.Path]::GetFullPath($Distribution) } else { "$root/dist" }
$version = '0.1.0-beta.1'
$portable = 'Rove-Portable-Windows-x64.zip'
$bundle = "Rove-$version-x64-shell.zip"
$setup = 'RoveSetup-x64.exe'
$buildManifest = "$root/target/release/rove-build.json"

$withShell = $IncludeShellBundle -or $IncludeSignedShell
& "$PSScriptRoot/Verify-RoveBuild.ps1" -ExpectedVersion $version -RequireShell:$withShell
$compiler = & "$PSScriptRoot/Get-Compiler.ps1"
$files = @(
    $gui, $cli, "$root/assets/Rove.ico", "$root/LICENSE", "$root/README.md", "$PSScriptRoot/INSTALL.md",
    "$root/RELEASES.md", "$root/SECURITY.md", "$root/THIRD_PARTY_NOTICES.md", "$root/benchmarks/BENCHMARKS.md",
    "$root/docs/dependencies/sbom.cdx.json", "$root/docs/dependencies/rustsec.json", "$buildManifest"
)
$shellFiles = @('RoveShell.dll','RoveShell.msix','Manage-RoveShell.ps1','README.md','Rove.png',
    'THIRD_PARTY_NOTICES.md','sbom.cdx.json','LICENSE') | ForEach-Object { "$shell/$_" }

function Assert-RoveX64([string] $Image) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Image))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { throw "Invalid image $Image" }
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw "Expected x64 PE image for $Image"
        }
    } finally { $reader.Dispose() }
    $imports = & $dumpbin /nologo /dependents $Image
    if ($LASTEXITCODE) { throw "Unable to inspect imports of $Image" }
    $dlls = @($imports | Where-Object { $_ -match '^\s+\S+\.dll\s*$' } | ForEach-Object { $_.Trim() })
    if (!$dlls.Count) { throw "Could not read imported DLLs from $Image" }
    $runtime = $dlls -match '^(?:vcruntime|msvcp|msvcr\d|concrt|vcomp|ucrtbased)'
    if ($runtime) { throw "$Image requires $runtime. Rebuild with the static MSVC runtime." }
    Write-Host "$([IO.Path]::GetFileName($Image)) imports $($dlls -join ', ')"
}

function New-RoveArchive([string] $Destination, [string[]] $Sources) {
    $expected = @{}
    foreach ($source in $Sources) {
        $name = [IO.Path]::GetFileName($source)
        $expected.Add($name, (Get-FileHash -LiteralPath $source).Hash)
    }
    & $cli create $Destination @Sources --mode maximum --threads 1
    if ($LASTEXITCODE) { throw "Rove could not create $Destination" }
    & $cli test $Destination
    if ($LASTEXITCODE) { throw "Rove could not verify $Destination" }
    # Check every path and every byte independently using .NET ZIP + SHA-256.
    $zip = [IO.Compression.ZipFile]::OpenRead($Destination)
    try {
        foreach ($item in $zip.Entries) {
            if (!$expected.ContainsKey($item.FullName)) { throw "Unexpected member $($item.FullName)" }
            $stream = $item.Open()
            try { $hash = (Get-FileHash -InputStream $stream).Hash } finally { $stream.Dispose() }
            if ($hash -ne $expected[$item.FullName]) { throw "Incorrect bytes in $($item.FullName)" }
            $expected.Remove($item.FullName)
        }
        if ($expected.Count) { throw "Files missing from $Destination" }
    } finally { $zip.Dispose() }
}

$vswhere = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
$dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
    -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' | Sort-Object -Descending | Select-Object -First 1
if (!$dumpbin) { throw 'Install the x64 MSVC build tools before packaging.' }
Assert-RoveX64 $cli
Assert-RoveX64 $gui
if ((& $cli --version) -ne "rove $version" -or $LASTEXITCODE) { throw 'CLI and packaging versions differ.' }
$lockText = [IO.File]::ReadAllText("$root/Cargo.lock").Replace([string][char]13, '')
$lockHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($lockText)))
$audit = Get-Content "$root/docs/dependencies/rustsec.json" -Raw | ConvertFrom-Json
if ($audit.lockSha256Lf -ne $lockHash -or $audit.report.vulnerabilities.count -ne 0) {
    $message = 'Audit is stale or contains known vulnerabilities. Run python scripts/audit.py and review the results.'
    if ($RequireFreshAudit) { throw $message }
    Write-Warning $message
}
if ($IncludeSignedShell) {
    foreach ($artifact in $gui,"$shell/RoveShell.msix","$shell/RoveShell.dll","$shell/Manage-RoveShell.ps1") {
        $signature = Get-AuthenticodeSignature -LiteralPath $artifact
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -cne 'CN=Rove Contributors') {
            throw "Untrusted or unsigned $artifact. A trusted Rove signature is required. Use -IncludeShellBundle for the unsigned preview."
        }
    }
}

# A new staging folder makes repeated no-overwrite ZIP creation safe.
$work = [IO.Directory]::CreateDirectory("$root/target/packaging/$([guid]::NewGuid().ToString('N'))").FullName
$artifacts = @($setup, $portable)
$documents = [ordered]@{
    'RELEASE_NOTES.md' = "$root/docs/release/RELEASE_NOTES.md"
    'INSTALLATION_GUIDE.md' = "$root/docs/release/INSTALLATION_GUIDE.md"
    'BENCHMARK_REPORT.md' = "$root/docs/release/BENCHMARK_REPORT.md"
    'SECURITY_REPORT.md' = "$root/docs/release/SECURITY_REPORT.md"
    'PRIVACY_AUDIT.md' = "$root/docs/release/PRIVACY_AUDIT.md"
    'KNOWN_ISSUES.md' = "$root/docs/release/KNOWN_ISSUES.md"
    'THIRD_PARTY_NOTICES.md' = "$root/THIRD_PARTY_NOTICES.md"
    'LICENSE' = "$root/LICENSE"
    'SBOM.json' = "$root/docs/dependencies/sbom.cdx.json"
}
$issOptions = @('--no-ide-signtools', '--no-signing', "--output-dir=$work")
if ($IncludeSignedShell) { $issOptions += '--define=ModernEnabled' }
$compiled = & $compiler @issOptions "$PSScriptRoot/Rove.iss" 2>&1
$result = $LASTEXITCODE
$compiled | Set-Content -LiteralPath "$work/inno.log"
if ($result) {
    $compiled | Select-Object -Last 20 | Write-Host
    throw "Inno compiler exited with $result"
}
Assert-RoveX64 "$work/$setup"
$build = [Diagnostics.FileVersionInfo]::GetVersionInfo("$work/$setup")
if ($build.ProductName.Trim() -cne 'Rove' -or $build.ProductVersion -cne $version -or
    $build.FileVersionRaw -ne [version]'0.1.0.1') { throw 'Unexpected setup version.' }
Write-Host "Verified x64 setup. Compiler transcript $work/inno.log"
New-RoveArchive "$work/$portable" $files
foreach ($entry in $documents.GetEnumerator()) {
    Copy-Item -LiteralPath $entry.Value -Destination "$work/$($entry.Key)"
    $artifacts += $entry.Key
}
if ($withShell) {
    Assert-RoveX64 "$shell/RoveShell.dll"
    New-RoveArchive "$work/$bundle" $shellFiles
    $artifacts += $bundle
}

& "$PSScriptRoot/Verify-RoveBuild.ps1" -ExpectedVersion $version -RequireShell:$withShell
[void][IO.Directory]::CreateDirectory($dist)
$checksums = foreach ($file in $artifacts) {
    $hash = (Get-FileHash -LiteralPath "$work/$file").Hash
    Copy-Item -LiteralPath "$work/$file" -Destination "$dist/$file" -Force
    if ((Get-FileHash -LiteralPath "$dist/$file").Hash -ne $hash) { throw "Publish checksum mismatch for $file" }
    "$($hash.ToLowerInvariant())  $file"
}
$checksums | Set-Content -Encoding ascii -LiteralPath "$dist/SHA256SUMS.txt"
Write-Host "Unsigned developer preview in $dist"
$checksums
