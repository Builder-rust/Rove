#Requires -Version 7.2
param([switch] $Shell)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath("$PSScriptRoot/..")
$names = [Collections.Generic.List[string]]::new()
if ($Shell) {
    foreach ($name in 'Cargo.toml','Cargo.lock','AppxManifest.xml','build.ps1','build.rs','exports.def',
        'Manage-RoveShell.ps1','README.md','THIRD_PARTY_NOTICES.md','sbom.cdx.json') {
        $names.Add("windows-integration/modern/$name")
    }
    $names.Add('assets/Rove.png')
    $names.Add('LICENSE')
    $components = @('windows-integration/modern/src')
} else {
    foreach ($relative in 'Cargo.toml','Cargo.lock','.cargo/config.toml','assets/Rove.ico',
        'installer/Build-RoveRelease.ps1') {
        $names.Add($relative)
    }
    $components = 'adaptive-engine','archive-cli','archive-codecs','archive-core','archive-formats',
        'archive-graphql','archive-gui','archive-security','resource-manager'
}
foreach ($component in $components) {
    foreach ($file in (Get-ChildItem -LiteralPath "$root/$component" -File -Recurse)) {
        if ($file.Extension -in '.rs','.toml','.rc','.manifest') {
            $names.Add([IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/'))
        }
    }
}
$names.Sort([StringComparer]::Ordinal)
$records = foreach ($relative in $names) {
    $fileHash = (Get-FileHash -LiteralPath "$root/$relative" -Algorithm SHA256).Hash
    "$fileHash $relative"
}
[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
    [Text.Encoding]::UTF8.GetBytes(($records -join "`n")))).ToLowerInvariant()
