#Requires -Version 7.2
# Verify an existing portable installation or the exact matching system toolchain.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell 7 on Windows.' }
$cache = [IO.Path]::GetFullPath("$PSScriptRoot/../.tools/rove-setup/Inno")
$candidates = @($cache, "$env:LOCALAPPDATA/Programs/Inno Setup 7", "$env:ProgramFiles/Inno Setup 7")
$local = $candidates | Where-Object { Test-Path -LiteralPath "$_/ISCC.exe" -PathType Leaf } | Select-Object -First 1
if (!$local) { throw "Inno Setup 7.1.1 x64 not found. See installer/README.md." }
$compiler = Join-Path $local 'ISCC.exe'
# Check cached executables and the setup stubs before invoking the compiler.
$tools = @{
    'ISCC.exe' = 'E0F9F1DC32032650C6629F6DEE41EB6D20BA140E4E3C07C25D8A24F9BA781644'
    'ISCmplr.dll' = '7BF5943088E20AB95863A640D99C0234CF98E57850AF82CDB465589F994D87DE'
    'ISPP.dll' = 'FEF3C09323FFBCEAD73C306AA2626FC7DD1E316BF1A55D541D925286E5366015'
    'ISPPBuiltins.iss' = 'CF7E509E2F0356B06F302D0E748BC8694A20114E5C00D7A0654183D5FE7F15A7'
    'Default.isl' = 'F2BBF8236200FD41919AC9CFDE05841066AE4194DEB36D06DC9445FDEF99883B'
    'islzma-x64.dll' = '40FF69AC37464035CEC3338637F360F035F69BEFF8263C47F5913CBAC8813158'
    'Setup.e64' = 'DB68B336A2FDEBD91850880AB51D7DD3B7A2E9E161BE19E8F568A6802AD43A73'
    'SetupCustomStyle.e64' = '365C27C84CA49F23709E72768001CCDB27D25894A6566159E52DF715C88EDD51'
    'SetupLdr.e64' = '9D58CB13ADD71E36C2057AB49549C5D1AD5005495CAC93D2EB951C5D3004C9DA'
}
foreach ($item in $tools.GetEnumerator()) {
    if ((Get-FileHash -LiteralPath (Join-Path $local $item.Key)).Hash -ne $item.Value) {
        throw "Unexpected Inno Setup file $($item.Key)"
    }
}
$sig = Get-AuthenticodeSignature -LiteralPath $compiler
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notlike 'CN=Pyrsys B.V.,*') {
    throw 'The Inno Setup publisher signature was not verified.'
}
if ((& $compiler --version) -ne '7.1.1' -or $LASTEXITCODE) { throw 'Expected Inno Setup 7.1.1 x64.' }
$compiler
