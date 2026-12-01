$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '../tools/download-candidate.ps1')
Add-Type -AssemblyName System.IO.Compression.FileSystem
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ('magneton-download-test-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($testRoot) | Out-Null
function New-TestArchive {
    param($Name, [switch]$Unsafe, [switch]$MissingChecksum, [switch]$BadImageChecksum, [switch]$PlainChecksum)
    $source = Join-Path $testRoot "$Name-source"
    [IO.Directory]::CreateDirectory($source) | Out-Null
    $image = Join-Path $source 'fixture.img.zst'
    [IO.File]::WriteAllText($image, 'checksum fixture, not a disk image')
    $hash = (Get-FileHash $image -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($BadImageChecksum) { $hash = '0' * 64 }
    $prefix = if ($PlainChecksum) { '' } else { './' }
    [IO.File]::WriteAllText((Join-Path $source 'SHA256SUMS'), $(if ($MissingChecksum) { 'no image entry' } else { "$hash  ${prefix}fixture.img.zst`n" }))
    $zip = Join-Path $testRoot "$Name.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($source, $zip)
    if ($Unsafe) {
        $archive = [IO.Compression.ZipFile]::Open($zip, [IO.Compression.ZipArchiveMode]::Update)
        try { $archive.CreateEntry('../outside.txt') | Out-Null } finally { $archive.Dispose() }
    }
    return $zip
}
function Assert-Failure {
    param([scriptblock]$Action, [string]$Message)
    try { & $Action *> $null } catch {
        if ($_.Exception.Message -notlike "*$Message*") { throw }
        return
    }
    throw "Expected failure: $Message"
}
try {
    $zip = New-TestArchive good
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    $output = Join-Path $testRoot good-output
    Expand-VerifiedCandidate $zip $hash $output *> $null
    if (-not (Test-Path (Join-Path $output 'fixture.img.zst'))) { throw 'Image was not extracted' }
    Assert-Failure { Expand-VerifiedCandidate $zip ('0' * 64) (Join-Path $testRoot bad-digest) } 'ZIP SHA256 mismatch'
    $unsafe = New-TestArchive unsafe -Unsafe
    $unsafeHash = (Get-FileHash $unsafe -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-Failure { Expand-VerifiedCandidate $unsafe $unsafeHash (Join-Path $testRoot unsafe-output) } 'Unsafe ZIP entry'
    if (Test-Path (Join-Path $testRoot outside.txt)) { throw 'Path traversal wrote outside extraction directory' }
    $missing = New-TestArchive missing -MissingChecksum
    $missingHash = (Get-FileHash $missing -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-Failure { Expand-VerifiedCandidate $missing $missingHash (Join-Path $testRoot missing-output) } 'exactly one compressed-image checksum'
    $badImage = New-TestArchive bad-image -BadImageChecksum
    $badImageZipHash = (Get-FileHash $badImage -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-Failure { Expand-VerifiedCandidate $badImage $badImageZipHash (Join-Path $testRoot bad-image-output) } 'Compressed image SHA256 mismatch'
    [IO.File]::WriteAllText((Join-Path $output 'fixture.img.zst'), 'tampered')
    # Re-extraction overwrites the tampered local copy only after ZIP verification.
    Expand-VerifiedCandidate $zip $hash $output *> $null
    if ([IO.File]::ReadAllText((Join-Path $output 'fixture.img.zst')) -ne 'checksum fixture, not a disk image') { throw 'Verified re-extraction failed' }
    $installer = New-TestArchive installer -PlainChecksum
    $installerHash = (Get-FileHash $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    Expand-VerifiedCandidate $installer $installerHash (Join-Path $testRoot installer-output) *> $null
    $script = Join-Path $PSScriptRoot '../tools/download-candidate.ps1'
    function gh {
        $global:LASTEXITCODE = 0
        '{"artifacts":[{"id":1,"name":"magneton-trixie-old","expired":false},{"id":2,"name":"tillyos-installer","expired":false},{"id":3,"name":"tillyos-magneton-debian13-installer-arm64","expired":false}]}'
    }
    $selected = & $script -RunId 123 -ArtifactName tillyos-installer -MetadataOnly
    if ($selected.id -ne 2) { throw 'Named installer artifact selection failed' }
    $default = & $script -RunId 123 -MetadataOnly
    if ($default.id -ne 3) { throw 'Default installer artifact selection failed' }
    Write-Host 'PASS: ZIP/image verification and failures, unsafe path, re-extraction, installer checksum format, named and default installer selection (9 cases).'
} finally {
    $resolved = [IO.Path]::GetFullPath($testRoot)
    $tempBase = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
    if (-not $resolved.StartsWith($tempBase, [StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe test cleanup path' }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
