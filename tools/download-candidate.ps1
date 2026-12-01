param(
    [long]$RunId = 0,
    [string]$Repository = 'macg4dave/TillyOS',
    [string]$Destination = '',
    [switch]$MetadataOnly,
    [switch]$ReportsOnly,
    [string]$ArtifactName = 'magneton-trixie-*'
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
Test-CandidateImage -Directory $directory
}
function Test-CandidateImage {
    param([string]$Directory)
$sums = Get-Content -LiteralPath (Join-Path $directory 'SHA256SUMS')
$verified = 0
foreach ($line in $sums) {
    if ($line -match '^([0-9a-f]{64})\s+(?:\./)?([^/\\]+\.img\.zst)$') {
        $expected = $Matches[1]; $file = Join-Path $directory $Matches[2]
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) { throw 'Compressed image SHA256 mismatch.' }
        Write-Host "Verified image SHA256: $expected"
        $verified++
    }
}
if ($verified -ne 1) { throw 'Expected exactly one compressed-image checksum.' }
}
if ($MyInvocation.InvocationName -eq '.') { return }
if ($ArtifactName -ne 'magneton-trixie-*' -and ($RunId -le 0 -or $ReportsOnly)) {
    throw 'Named installer artifacts require an explicit RunId and full verified download.'
}
if ($RunId -le 0) {
    $runs = & gh api "repos/$Repository/actions/workflows/magneton-image.yml/runs?branch=magneton-testing&status=success&per_page=30"
    if ($LASTEXITCODE -ne 0) { throw 'Cannot discover successful candidate runs.' }
    foreach ($run in ((($runs -join "`n") | ConvertFrom-Json).workflow_runs)) {
        $items = & gh api "repos/$Repository/actions/runs/$($run.id)/artifacts"
        if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect candidate artifacts.' }
        if (@((($items -join "`n") | ConvertFrom-Json).artifacts | Where-Object { $_.name -like 'magneton-trixie-*' -and -not $_.expired }).Count -eq 1) { $RunId = $run.id; break }
    }
    if ($RunId -le 0) { throw 'No successful unexpired candidate found.' }
}
if (-not $Destination) { $Destination = "build/images/github-$RunId" }

$raw = & gh api "repos/$Repository/actions/runs/$RunId/artifacts"
if ($LASTEXITCODE -ne 0) { throw 'Cannot read workflow artifacts; check gh auth status.' }
$artifacts = @((($raw -join "`n") | ConvertFrom-Json).artifacts | Where-Object { $_.name -like $ArtifactName -and -not $_.expired })
if ($artifacts.Count -ne 1) { throw 'Expected exactly one unexpired candidate artifact.' }
$artifact = $artifacts[0]
if ($MetadataOnly) { $artifact | Select-Object id,name,size_in_bytes,digest,expires_at; exit 0 }
if ($artifact.digest -notmatch '^sha256:[0-9a-f]{64}$') { throw 'Artifact has no SHA256 digest.' }
$directory = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Destination))
[IO.Directory]::CreateDirectory($directory) | Out-Null
$metadataPath = Join-Path $directory 'artifact.json'
if (-not $ReportsOnly -and (Test-Path -LiteralPath $metadataPath) -and (Test-Path -LiteralPath (Join-Path $directory 'SHA256SUMS'))) {
    $cached = Get-Content -Raw -LiteralPath $metadataPath | ConvertFrom-Json
    if ($cached.id -eq $artifact.id -and $cached.digest -eq $artifact.digest -and @(Get-ChildItem -LiteralPath $directory -Filter '*.img.zst').Count -eq 1) {
        Test-CandidateImage -Directory $directory
        Write-Host "Reused verified local candidate in $directory"
        exit 0
    }
}
$artifact | Select-Object id,name,size_in_bytes,digest,expires_at | ConvertTo-Json | Set-Content -LiteralPath $metadataPath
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
    $client.DefaultRequestHeaders.UserAgent.ParseAdd('TillyOS')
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
@{url=$signedUrl; size=[long]$artifact.size_in_bytes; destination=$directory; download=$true} | ConvertTo-Json -Compress | & python (Join-Path $PSScriptRoot 'artifact-reports.py')
if ($LASTEXITCODE -ne 0) { throw 'Range download failed; completed bytes retained for resumption.' }
Expand-VerifiedCandidate -ArchivePath $partial -ExpectedDigest ($artifact.digest -replace '^sha256:', '') -Directory $directory
Remove-Item -LiteralPath $partial
foreach ($temporary in @($chunk,$headers)) { if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary } }
Write-Host "Verified candidate extracted to $directory"
