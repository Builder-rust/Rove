@echo off
setlocal DisableDelayedExpansion
set "ROVE_BATCH_FILE=%~f0"
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -Command "$t = [IO.File]::ReadAllText($env:ROVE_BATCH_FILE); $m = ':ROVE_' + 'DOWNLOAD'; $i = $t.IndexOf($m, [StringComparison]::Ordinal); if ($i -lt 0) { exit 1 }; & ([scriptblock]::Create($t.Substring($i + $m.Length)))"
exit /b %errorlevel%
:ROVE_DOWNLOAD
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# This downloader never runs the unsigned installer. It is pinned to beta.1.
$official = [uri]'https://github.com/Builder-rust/Rove/releases/download/v0.1.0-beta.1/RoveSetup.exe'
$expected = '631EF535B32A344A6FEB620590260F112AEEBB624B8A6C11685A6A432D1324F5'
$assetHosts = @('release-assets.githubusercontent.com', 'objects.githubusercontent.com')
$maxBytes = 64MB
$client = $null
$timeout = $null
$ownedStage = $null
$status = 1
try {
    if (-not $env:USERPROFILE -or -not [IO.Path]::IsPathRooted($env:USERPROFILE)) {
        throw 'Windows did not provide a usable user profile path.'
    }
    $downloads = Join-Path $env:USERPROFILE 'Downloads'
    if (-not [IO.Directory]::Exists($downloads)) { throw "Downloads folder not found: $downloads" }
    $destination = Join-Path $downloads 'RoveSetup.exe'
    if (Test-Path -LiteralPath $destination) {
        throw "A file or folder already exists at $destination. Move or rename it before downloading again."
    }

    Add-Type -AssemblyName System.Net.Http
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $handler = [Net.Http.HttpClientHandler]::new()
    $handler.AllowAutoRedirect = $false
    $handler.UseCookies = $false
    $client = [Net.Http.HttpClient]::new($handler)
    $client.DefaultRequestHeaders.UserAgent.ParseAdd('Rove-Download/0.1.0-beta.1')
    $timeout = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(90))

    Write-Host 'Downloading the Rove beta.1 Windows x64 installer from GitHub...'
    $u = $official
    for ($i = 0; $i -le 2; $i++) {
        $request = [Net.Http.HttpRequestMessage]::new([Net.Http.HttpMethod]::Get, $u)
        $response = $null
        try {
            $request.Headers.CacheControl = [Net.Http.Headers.CacheControlHeaderValue]::new()
            $request.Headers.CacheControl.NoCache = $true
            try {
                $response = $client.SendAsync($request, [Net.Http.HttpCompletionOption]::ResponseHeadersRead, $timeout.Token).GetAwaiter().GetResult()
            } catch {
                throw 'Could not reach the official GitHub release. Check your connection and try again.'
            }
            $http = [int]$response.StatusCode
            if ($http -in @(301,302,303,307,308)) {
                if ($i -eq 2 -or -not $response.Headers.Location) { throw 'GitHub returned an unexpected redirect.' }
                $u = [uri]::new($u, $response.Headers.Location)
                if ($u.Scheme -cne 'https' -or $u.Port -ne 443 -or $u.UserInfo -or
                    $u.Fragment -or $assetHosts -cnotcontains $u.IdnHost) {
                    throw 'The release redirected to an unapproved address.'
                }
                continue
            }
            if ($http -ne 200) { throw "GitHub returned HTTP $http. No installer was saved." }
            if ($response.Content.Headers.ContentLength -gt $maxBytes) { throw 'The download exceeds its size limit.' }
            $candidate = Join-Path $downloads ('.rove-download-' + [guid]::NewGuid().ToString('N') + '.tmp')
            $out = [IO.File]::Open($candidate, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
            $ownedStage = $candidate
            try {
                $stream = $response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
                try {
                    $buf = New-Object byte[] 65536
                    $size = 0L
                    while (($n = $stream.ReadAsync($buf, 0, $buf.Length, $timeout.Token).GetAwaiter().GetResult()) -gt 0) {
                        $size += $n
                        if ($size -gt $maxBytes) { throw 'The download exceeds its size limit.' }
                        $out.Write($buf, 0, $n)
                    }
                } finally { $stream.Dispose() }
            } finally { $out.Dispose() }
            break
        } finally {
            if ($response) { $response.Dispose() }
            $request.Dispose()
        }
    }

    if (-not $ownedStage) { throw 'No installer was downloaded.' }
    $file = [IO.File]::OpenRead($ownedStage)
    try {
        $sha256 = [Security.Cryptography.SHA256]::Create()
        try { $digest = [BitConverter]::ToString($sha256.ComputeHash($file)).Replace('-', '') }
        finally { $sha256.Dispose() }
    } finally { $file.Dispose() }
    if ($digest -cne $expected) {
        throw 'The installer does not match the pinned beta.1 SHA-256. No installer was saved.'
    }
    # Do not let a scripted download lose the Windows Internet zone mark.
    $zone = '[ZoneTransfer]', 'ZoneId=3', ('HostUrl=' + $official.AbsoluteUri)
    Set-Content -LiteralPath $ownedStage -Stream 'Zone.Identifier' -Value $zone -Encoding Ascii
    if ((Get-Content -LiteralPath $ownedStage -Stream 'Zone.Identifier' -Raw) -cnotmatch '(?m)^ZoneId=3\r?$') {
        throw 'Could not verify Windows Internet-download marking. No installer was saved.'
    }
    # The stage is in the same folder, so this move keeps its zone mark and fails if a file appeared meanwhile.
    [IO.File]::Move($ownedStage, $destination)
    $ownedStage = $null
    Write-Host "Saved: $destination"
    Write-Host "Verified SHA-256: $expected"
    Write-Host 'This is an unsigned prerelease. Nothing was run or installed.'
    Write-Host 'Review the file before deciding whether to open it. Keep Windows protections enabled.'
    $status = 0
} catch {
    Write-Host "Rove download stopped: $($_.Exception.Message)" -ForegroundColor Red
} finally {
    if ($client) { $client.Dispose() }
    if ($timeout) { $timeout.Dispose() }
    if ($ownedStage -and [IO.File]::Exists($ownedStage)) {
        try { [IO.File]::Delete($ownedStage) } catch { Write-Host "Could not remove temporary file: $ownedStage" }
    }
}
exit $status
