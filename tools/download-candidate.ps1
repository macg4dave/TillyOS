param(
    [long]$RunId = 0,
    [string]$Repository = 'macg4dave/imagebuilder',
    [string]$Destination = "build/candidate-$RunId",
    [switch]$MetadataOnly,
    [switch]$ReportsOnly
)
$ErrorActionPreference = 'Stop'
function Expand-VerifiedCandidate {
    param([string]$ArchivePath, [string]$ExpectedDigest, [string]$Directory)
    $partial = [IO.Path]::GetFullPath($ArchivePath)
    $directory = [IO.Path]::GetFullPath($Directory)
    [IO.Directory]::CreateDirectory($directory) | Out-Null
$digest = (Get-FileHash -LiteralPath $partial -Algorithm SHA256).Hash.ToLowerInvariant()
if ($digest -ne $ExpectedDigest) { throw 'Artifact ZIP SHA256 mismatch; do not extract.' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($partial)
try {
    foreach ($entry in $archive.Entries) {
        $target = [IO.Path]::GetFullPath((Join-Path $directory $entry.FullName))
        if (-not $target.StartsWith($directory + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe ZIP entry path.' }
        if ($entry.Name -eq '') { [IO.Directory]::CreateDirectory($target) | Out-Null; continue }
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target)) | Out-Null
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $target, $true)
    }
} finally { $archive.Dispose() }
$sums = Get-Content -LiteralPath (Join-Path $directory 'SHA256SUMS')
$verified = 0
foreach ($line in $sums) {
    if ($line -match '^([0-9a-f]{64})\s+\./([^/\\]+\.img\.zst)$') {
        $expected = $Matches[1]; $file = Join-Path $directory $Matches[2]
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) { throw 'Compressed image SHA256 mismatch.' }
        Write-Host "Verified image SHA256: $expected"
        $verified++
    }
}
if ($verified -ne 1) { throw 'Expected exactly one compressed-image checksum.' }
}
if ($MyInvocation.InvocationName -eq '.') { return }
if ($RunId -le 0) { throw 'A positive RunId is required.' }

$raw = & gh api "repos/$Repository/actions/runs/$RunId/artifacts"
if ($LASTEXITCODE -ne 0) { throw 'Cannot read workflow artifacts; check gh auth status.' }
$artifacts = @((($raw -join "`n") | ConvertFrom-Json).artifacts | Where-Object { $_.name -like 'magneton-trixie-*' -and -not $_.expired })
if ($artifacts.Count -ne 1) { throw 'Expected exactly one unexpired candidate artifact.' }
$artifact = $artifacts[0]
if ($MetadataOnly) { $artifact | Select-Object id,name,size_in_bytes,digest,expires_at; exit 0 }
if ($artifact.digest -notmatch '^sha256:[0-9a-f]{64}$') { throw 'Artifact has no SHA256 digest.' }
$directory = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Destination))
[IO.Directory]::CreateDirectory($directory) | Out-Null
$partial = Join-Path $directory 'candidate.zip.partial'
$chunk = Join-Path $directory 'candidate.chunk'
$headers = Join-Path $directory 'candidate.headers'

# Get the temporary URL without logging either token or signed URL. Bounded
# range requests avoid long-lived connections; a failed request keeps completed
# bytes for the next invocation. No automatic retry or TLS bypass.
Add-Type -AssemblyName System.Net.Http
$handler = [Net.Http.HttpClientHandler]::new()
$handler.AllowAutoRedirect = $false
$client = [Net.Http.HttpClient]::new($handler)
$token = (& gh auth token) -join ''
if ($LASTEXITCODE -ne 0) { throw 'Cannot obtain GitHub CLI credentials.' }
try {
    $client.DefaultRequestHeaders.UserAgent.ParseAdd('magneton-imagebuilder')
    $client.DefaultRequestHeaders.Authorization = [Net.Http.Headers.AuthenticationHeaderValue]::new('Bearer', $token)
    $response = $client.GetAsync("https://api.github.com/repos/$Repository/actions/artifacts/$($artifact.id)/zip").GetAwaiter().GetResult()
    if ([int]$response.StatusCode -ne 302) { throw "Artifact redirect failed: $($response.StatusCode)" }
    $signedUrl = $response.Headers.Location.AbsoluteUri
    $response.Dispose()
} finally { $token = $null; $client.Dispose(); $handler.Dispose() }
if ($signedUrl -notmatch '^https://') { throw 'Non-HTTPS artifact URL rejected.' }
if ($ReportsOnly) {
    @{url=$signedUrl; size=[long]$artifact.size_in_bytes; destination=$directory} | ConvertTo-Json -Compress | & python (Join-Path $PSScriptRoot 'artifact-reports.py')
    if ($LASTEXITCODE -ne 0) { throw 'Report retrieval failed.' }
    Get-Content -LiteralPath (Join-Path $directory 'SHA256SUMS')
    exit 0
}
$position = 0L
if (Test-Path -LiteralPath $partial) { $position = (Get-Item -LiteralPath $partial).Length }
$size = [long]$artifact.size_in_bytes
if ($position -gt $size) { throw 'Partial file exceeds artifact size; preserve it and inspect before restarting.' }
while ($position -lt $size) {
    $end = [Math]::Min($position + 16MB - 1, $size - 1)
    & curl.exe --fail --silent --show-error --range "$position-$end" --dump-header $headers --output $chunk $signedUrl
    if ($LASTEXITCODE -ne 0) { throw 'Range download failed; rerun this command to resume completed ranges.' }
    $contentRange = [IO.File]::ReadAllText($headers)
    if ($contentRange -notmatch "(?im)^content-range:\s*bytes $position-$end/$size\s*$") { throw 'Server did not honor the requested artifact range.' }
    if ((Get-Item -LiteralPath $chunk).Length -ne ($end - $position + 1)) { throw 'Truncated artifact range.' }
    $inputStream = [IO.File]::OpenRead($chunk)
    $outputStream = [IO.File]::Open($partial, [IO.FileMode]::Append, [IO.FileAccess]::Write)
    try { $inputStream.CopyTo($outputStream) } finally { $inputStream.Dispose(); $outputStream.Dispose() }
    $position = (Get-Item -LiteralPath $partial).Length
    Write-Host ("Downloaded {0:N0} / {1:N0} MiB" -f ($position / 1MB), ($size / 1MB))
}
Expand-VerifiedCandidate -ArchivePath $partial -ExpectedDigest ($artifact.digest -replace '^sha256:', '') -Directory $directory
Remove-Item -LiteralPath $partial,$chunk,$headers
Write-Host "Verified candidate extracted to $directory"
