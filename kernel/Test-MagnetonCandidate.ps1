param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9]+$')]
    [string]$RunId,
    [Parameter(Mandatory)]
    [ValidatePattern('^[A-Za-z0-9][A-Za-z0-9_.@-]+$')]
    [string]$Device,
    [Parameter(Mandatory)]
    [string]$IdentityFile,
    [string]$ControllerDirectory = $PSScriptRoot
)

$ErrorActionPreference = 'Stop'
$repository = 'macg4dave/TillyOS'
$run = gh api "repos/$repository/actions/runs/$RunId" | ConvertFrom-Json
if ($LASTEXITCODE -or $run.head_branch -ne 'main' -or $run.path -ne '.github/workflows/magneton-kernel.yml' -or $run.event -eq 'pull_request') {
    throw 'Expected a Magneton kernel release run from main'
}
$approval = gh api "repos/$repository/actions/runs/$RunId/pending_deployments" | ConvertFrom-Json
if ($LASTEXITCODE -or 'magneton-hardware' -notin @($approval | ForEach-Object { $_.environment.name })) {
    throw 'The candidate must be waiting for hardware approval'
}

$root = Join-Path $ControllerDirectory "../build/magneton-hardware/$RunId/attempt-$($run.run_attempt)"
if (Test-Path (Join-Path $root 'hardware.log')) { throw 'This run already reached the device. Inspect its report before retrying.' }
New-Item -ItemType Directory -Force -Path $root | Out-Null
$root = (Resolve-Path $root).Path
$source = Join-Path $root 'repository'
$candidate = Join-Path $root 'candidate'
$artifacts = gh api "repos/$repository/actions/runs/$RunId/artifacts" | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'Cannot list the candidate artifacts' }
$headers = @{ Authorization = ('Bearer ' + (gh auth token)); Accept = 'application/vnd.github+json' }
if ($LASTEXITCODE) { throw 'Cannot authenticate artifact downloads' }

function Get-CandidateArtifact($Name, $Destination) {
    $artifact = @($artifacts.artifacts | Where-Object Name -eq $Name)
    if ($artifact.Count -ne 1 -or $artifact[0].digest -notmatch '^sha256:([a-f0-9]{64})$') {
        throw "Missing artifact or checksum: $Name"
    }
    $digest = $Matches[1]
    $zip = Join-Path $root "$Name.zip"
    $verified = Join-Path $root "$Name.verified"
    if ((Test-Path $Destination) -and (Test-Path $verified) -and (Get-Content $verified) -eq $digest) { return }
    if ((Test-Path $zip) -and (Get-FileHash $zip).Hash -eq $digest) {
        [IO.Compression.ZipFile]::ExtractToDirectory($zip, $Destination, $true)
        Set-Content -LiteralPath $verified -Value $digest
        Remove-Item -LiteralPath $zip
        return
    }
    try {
        $response = Invoke-WebRequest -Uri $artifact[0].archive_download_url -Headers $headers -MaximumRedirection 0 -ErrorAction Stop
    } catch {
        $response = $_.Exception.Response
    }
    $location = [uri]$response.Headers.Location
    if (-not $location.IsAbsoluteUri -or $location.Scheme -ne 'https') { throw "Cannot resolve artifact download: $Name" }
    $chunkSize = 1MB
    $size = [long]$artifact[0].size_in_bytes
    $chunks = [int][Math]::Ceiling($size / $chunkSize)
    if ($chunks -lt 1) { throw "Empty artifact: $Name" }
    $url = $location.AbsoluteUri
    0..($chunks - 1) | ForEach-Object -ThrottleLimit 8 -Parallel {
        $start = [long]$_ * $using:chunkSize
        $end = [Math]::Min($using:size, $start + $using:chunkSize) - 1
        $part = "$using:zip.$_"
        if ((Test-Path $part) -and (Get-Item -LiteralPath $part).Length -eq ($end - $start + 1)) { return }
        curl.exe --silent --fail --http1.1 --max-time 20 --retry 5 --retry-delay 2 --range "$start-$end" -o $part $using:url 2>$null
        if ($LASTEXITCODE -or (Get-Item -LiteralPath $part).Length -ne ($end - $start + 1)) {
            throw "Could not download artifact chunk $_"
        }
    }
    $output = [IO.File]::Create($zip)
    try {
        foreach ($index in 0..($chunks - 1)) {
            $part = "$zip.$index"
            $inputStream = [IO.File]::OpenRead($part)
            try { $inputStream.CopyTo($output) } finally { $inputStream.Dispose() }
            Remove-Item -LiteralPath $part
        }
    } finally {
        $output.Dispose()
    }
    if ((Get-FileHash $zip).Hash -ne $digest) { throw "Artifact checksum failed: $Name" }
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $Destination, $true)
    Set-Content -LiteralPath $verified -Value $digest
    Remove-Item -LiteralPath $zip
}

Get-CandidateArtifact magneton-test-apt $source
$manifest = Join-Path $source 'SHA256SUMS'
if (-not (Test-Path $manifest)) {
    Get-CandidateArtifact magneton-kernel-candidate $candidate
    $manifest = Join-Path $candidate 'SHA256SUMS'
}
$packages = Get-ChildItem $source -Filter '*.deb' -File -Recurse
$lines = @(Get-Content $manifest)
if ($lines.Count -ne $packages.Count) { throw 'Staging repository and candidate have different package counts' }
foreach ($line in $lines) {
    if ($line -notmatch '^([0-9a-f]{64})  ([A-Za-z0-9.+~_-]+\.deb)$') { throw 'Invalid manifest' }
    $hash = $Matches[1]
    $name = $Matches[2]
    $package = @($packages | Where-Object Name -eq $name)
    if ($package.Count -ne 1 -or (Get-FileHash $package[0].FullName).Hash -ne $hash) {
        throw "Staging package differs from the candidate manifest: $name"
    }
}
$image = @($packages | Where-Object Name -like 'linux-image-*_arm64.deb')
$meta = @($packages | Where-Object Name -like 'tillyos-kernel-magneton_*_arm64.deb')
if ($image.Count -ne 1 -or $image[0].Name -notmatch '^linux-image-([A-Za-z0-9.+-]+)_') { throw 'Missing candidate ABI' }
$abi = $Matches[1]
if ($meta.Count -ne 1 -or $meta[0].Name -notmatch '^tillyos-kernel-magneton_([0-9A-Za-z.+~-]+)_arm64\.deb$') { throw 'Missing candidate version' }
$version = $Matches[1]

$connection = @('-i', $IdentityFile, '-o', 'IdentitiesOnly=yes', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5')
$remote = ssh @connection $Device 'mktemp -d /tmp/tillyos-candidate.XXXXXXXX'
if ($LASTEXITCODE -or $remote -notmatch '^/tmp/tillyos-candidate\.[0-9A-Za-z]+$') { throw 'Cannot allocate device staging directory' }
$log = Join-Path $root 'hardware.log'
$archive = Join-Path $root 'repository.tar'
$result = [ordered]@{
    run_id = $RunId
    run_attempt = $run.run_attempt
    head_sha = $run.head_sha
    manifest_sha256 = (Get-FileHash $manifest).Hash.ToLowerInvariant()
    automated = 'fail'
}
function Restart-Magneton {
    $oldBoot = ssh @connection $Device 'cat /proc/sys/kernel/random/boot_id'
    if ($LASTEXITCODE) { throw 'Cannot read the current boot ID' }
    ssh @connection $Device 'sudo -n systemd-run --quiet --on-active=5s /usr/bin/systemctl reboot'
    if ($LASTEXITCODE) { throw 'Cannot schedule the test reboot' }
    $deadline = (Get-Date).AddMinutes(5)
    do {
        Start-Sleep -Seconds 10
        $newBoot = ssh @connection $Device 'cat /proc/sys/kernel/random/boot_id' 2>$null
        if ($LASTEXITCODE -eq 0 -and $newBoot -and $newBoot -ne $oldBoot) { return }
    } while ((Get-Date) -lt $deadline)
    throw 'Device did not return from the test reboot'
}

$rollbackArmed = $false
try {
    tar -cf $archive -C $source .
    if ($LASTEXITCODE) { throw 'Cannot archive test APT repository' }
    scp @connection -q $archive (Join-Path $ControllerDirectory 'magneton-device-test.sh') (Join-Path $ControllerDirectory 'magneton-audio-check.py') "${Device}:$remote/"
    if ($LASTEXITCODE) { throw 'Cannot copy the test repository to the device' }
    "Manifest SHA256: $($result.manifest_sha256)" | Set-Content $log
    $prepared = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh prepare $abi $remote/repository.tar $version"
    $code = $LASTEXITCODE
    $prepared | Tee-Object -FilePath $log -Append
    if ($code) { throw 'Upgrade or trial-slot preparation failed' }
    $previous = ($prepared | Where-Object { $_ -match '^previous_slot=' }) -replace '^previous_slot=', ''
    if ($previous -notmatch '^/dev/[A-Za-z0-9]+$') { throw 'Cannot identify the fallback slot' }
    Restart-Magneton
    $healthDeadline = (Get-Date).AddMinutes(1)
    do {
        $health = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh health $abi"
        $code = $LASTEXITCODE
        if (-not $code) { break }
        Start-Sleep -Seconds 5
    } while ((Get-Date) -lt $healthDeadline)
    $health | Tee-Object -FilePath $log -Append
    $slot = ($health | Where-Object { $_ -match '^boot_slot=' }) -replace '^boot_slot=', ''
    if ($code -or $slot -notmatch '^/dev/[A-Za-z0-9]+$' -or $slot -eq $previous) {
        ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh recover $abi $previous"
        if ($LASTEXITCODE -eq 0) { Restart-Magneton }
        throw 'Trial kernel failed its hardware or slot checks'
    }
    $audio = ssh @connection $Device "python3 $remote/magneton-audio-check.py"
    $code = $LASTEXITCODE
    $audio | Tee-Object -FilePath $log -Append
    if ($code) {
        ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh recover $abi $previous"
        if ($LASTEXITCODE -eq 0) { Restart-Magneton }
        throw 'Trial kernel failed the combined speaker and microphone check'
    }
    $rollbackArmed = $true
    $arming = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh arm-rollback $abi $previous"
    $code = $LASTEXITCODE
    $arming | Tee-Object -FilePath $log -Append
    if ($code) { throw 'Cannot arm the one-shot rollback test' }
    Restart-Magneton
    $unblessed = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh slot $abi"
    $code = $LASTEXITCODE
    $unblessed | Tee-Object -FilePath $log -Append
    if ($code -or "boot_slot=$slot" -notin $unblessed -or -not ($unblessed -match "^0\s+\d+\s+0\s+$slot\s*$")) {
        throw 'Trial slot did not exhaust its one boot attempt without being blessed'
    }
    Restart-Magneton
    $fallback = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh slot $abi"
    $code = $LASTEXITCODE
    $fallback | Tee-Object -FilePath $log -Append
    if ($code -or "boot_slot=$previous" -notin $fallback) { throw 'Firmware did not boot the previous slot' }
    $result.automated = 'pass'
    'Trial boot, hardware checks, acoustic loopback and firmware fallback passed.' | Tee-Object -FilePath $log -Append
} finally {
    if ($rollbackArmed) {
        ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh clear-rollback $abi"
        if ($LASTEXITCODE) { $result.automated = 'fail' }
    }
    ssh @connection $Device "rm -r -- $remote" 2>$null
    if ($LASTEXITCODE) { $result.automated = 'fail' }
    $result | ConvertTo-Json | Set-Content (Join-Path $root 'result.json')
}
if ($result.automated -ne 'pass') { throw 'Device test cleanup failed' }
