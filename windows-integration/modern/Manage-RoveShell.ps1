#Requires -Version 5.1
# Per-user package management. The installer should run this as the interactive user.
[CmdletBinding()]
param([Parameter(Mandatory)][ValidateSet('Register','Unregister','Check')][string]$Action)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$name = 'Rove.ArchiveManager'
$publisher = 'CN=Rove Contributors'
$package = Join-Path $PSScriptRoot 'RoveShell.msix'
if ([Environment]::OSVersion.Version.Build -lt 22000 -or ![Environment]::Is64BitProcess) {
    throw "Rove's modern menu requires Windows 11 x64 and 64-bit Windows PowerShell."
}

function Get-RoveIdentity {
    Get-AppxPackage -Name $name | Where-Object { $_.Name -ceq $name -and $_.Publisher -ceq $publisher }
}
if ($Action -eq 'Unregister') {
    foreach ($installed in @(Get-RoveIdentity)) {
        Remove-AppxPackage -Package $installed.PackageFullName -ErrorAction Stop
    }
    return
}

# Never use AllowUnsigned, install a certificate or change Windows security settings.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$msix = [IO.Compression.ZipFile]::OpenRead($package)
try {
    if (!$msix.GetEntry('AppxSignature.p7x')) {
        throw 'Unsigned preview. The Windows 11 menu requires a trusted signed Rove identity package. Use the classic menu.'
    }
    $reader = [IO.StreamReader]::new($msix.GetEntry('AppxManifest.xml').Open())
    try { [xml]$doc = $reader.ReadToEnd() } finally { $reader.Dispose() }
    $id = $doc.Package.Identity
    if ($id.Name -cne $name -or $id.Publisher -cne $publisher -or $id.ProcessorArchitecture -ne 'x64') {
        throw 'Unexpected Rove identity package.'
    }
} finally { $msix.Dispose() }
if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'Rove.png') -PathType Leaf)) {
    throw 'Missing Rove.png in the installation directory.'
}
# The desktop executable and command DLL are external to the signed package.
# Verify both independently before registering the package identity.
foreach ($file in 'RoveShell.msix','rove-desktop.exe','RoveShell.dll') {
    $path = Join-Path $PSScriptRoot $file
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Missing required file $file"
    }
    $sig = Get-AuthenticodeSignature -LiteralPath $path
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -cne $publisher) {
        throw "Missing, untrusted or unexpected publisher signature on $file."
    }
}
if ($Action -eq 'Check') { return }

$installed = @(Get-RoveIdentity)
if ($installed.Count -gt 0 -and [version]$installed[0].Version -gt [version]$id.Version) {
    throw "A newer Rove shell extension is installed."
}
if ($installed.Count -gt 0 -and [version]$installed[0].Version -eq [version]$id.Version) {
    # The MSIX package cannot be re-registered at another external location
    # unless its previous registration has been removed first.
    throw 'This Rove shell version is already installed. Unregister the old identity before reinstalling.'
}
Add-AppxPackage -Path $package -ExternalLocation $PSScriptRoot -ErrorAction Stop
if (!(Get-RoveIdentity)) { throw 'The Rove identity could not be confirmed.' }

# SIG # Begin signature block
# MIIFnQYJKoZIhvcNAQcCoIIFjjCCBYoCAQExDzANBglghkgBZQMEAgEFADB5Bgor
# BgEEAYI3AgEEoGswaTA0BgorBgEEAYI3AgEeMCYCAwEAAAQQH8w7YFlLCE63JNLG
# KX7zUQIBAAIBAAIBAAIBAAIBADAxMA0GCWCGSAFlAwQCAQUABCC9i3JPfTDvzfWH
# /Ug62Tt4vm5fLtlNvjVAeATq/WKIPaCCAxowggMWMIIB/qADAgECAhBxGhP2YZJw
# iUc2AmPr/HpzMA0GCSqGSIb3DQEBCwUAMBwxGjAYBgNVBAMMEVJvdmUgQ29udHJp
# YnV0b3JzMB4XDTI2MTIxMzA4MjIxMFoXDTI5MTIxMzA4MzIxMFowHDEaMBgGA1UE
# AwwRUm92ZSBDb250cmlidXRvcnMwggEiMA0GCSqGSIb3DQEBAQUAA4IBDwAwggEK
# AoIBAQDfuGp3IWQ9tGDEuKJJeFY00AgsWvc8iwt2CyINGc1EvWPBp8CwWHFMDPaI
# 7DVcstdU5H82aNmvZ3a6vCH9qeyYcfZBwuXP8VET0/hyZ6rUtaxrm0HFO9IeTWRx
# m2uPJEBjBNueFnJX3IowL32cKvt3PWFB5RTajrOFJzCNnaaTP59CcxTiMyzAjaMT
# DRaWYhD0T72WQJL0GtbU9DxnMTMwcJhffjtTG8sjCHpx3AgJelYURBewTrJstOYG
# tH+UpBxW0JQwjuyTTfXRMvTLFWZJQeoylZjhKfK2wbB//ZBsLIV8+K/yIB7srbBq
# +YTqljKD8OGaYSJ5/dG2GnKllU1ZAgMBAAGjVDBSMA4GA1UdDwEB/wQEAwIHgDAT
# BgNVHSUEDDAKBggrBgEFBQcDAzAMBgNVHRMBAf8EAjAAMB0GA1UdDgQWBBROe+as
# Rv3p5Nmr0b2DNyMJqkbzNTANBgkqhkiG9w0BAQsFAAOCAQEAOJVU6r/gkGSr4JeH
# CyiKsqWaaA2HeCl32xa/BAa9HeRbM40Oyj0Kpqe1jIM0D4jXViga5ssqk6qaJ8R0
# FehxOJXnXJl1opTFJ3436jKlOQUj1yLD8wPjmsa72gTrgee7/fGUsrKZItMBk3nE
# i2dsJk6KhmbUpQLqnfqGL+ywKu0jDDINc5/xgSmHCSq/2G2rYhJ6stfcwibe4+uk
# 0CwA6U+XsYOsgb+e84FJotkv/5GXl0iPXhhgSvyUE++jWOY8druM/cFS9hcO7bxF
# uVWBRaNlGT5OWmPoRzEBz3qvS7FHEHHYS13/xNwmFrEpU8AT7ZyC4z9ip+xajahu
# k/fXnjGCAdkwggHVAgEBMDAwHDEaMBgGA1UEAwwRUm92ZSBDb250cmlidXRvcnMC
# EHEaE/ZhknCJRzYCY+v8enMwDQYJYIZIAWUDBAIBBQCgfDAQBgorBgEEAYI3AgEM
# MQIwADAZBgkqhkiG9w0BCQMxDAYKKwYBBAGCNwIBBDAcBgorBgEEAYI3AgELMQ4w
# DAYKKwYBBAGCNwIBFTAvBgkqhkiG9w0BCQQxIgQgDnBdpS6YA53UhP6i/979hfjE
# z8ZT5j3xEsSu26q7cnQwDQYJKoZIhvcNAQEBBQAEggEASqoXi+T86cap/OFyjTHn
# BkyOwz0OAskjLsmrY7MbVIv4fG9G4BAgs7MM8qCzyphjbcrTnP/4CHCU2J2X/iRd
# Lff3XhVvXnRoQLM4Do6q21kYqLRsGiSahI5SDEshZD5mpMDJFnNMbNDTnh1j5D1u
# ddGk+dICB1/68xZpmaJJ4VO2NDA8fYd+Im2LRT4erEGLddTDAFeWVe6oxPEV6eiQ
# E1I2yfNkVgI4/3eXpPtm9liJwfThtY71iMNOxj2wkVA3QkMzUdDlP3YTX+iD+dqz
# RtQsAPyLgH/E1xsiBzZ8ZEOhWZAangWezl1dDJQ9w39H/fi0vVtaeMA7WJvecMFv
# JA==
# SIG # End signature block
