param(
    [ValidatePattern('^[0-9]+$')]
    [string]$RunId,
    [Parameter(Mandatory)]
    [ValidatePattern('^[A-Za-z0-9_.@-]+$')]
    [string]$Device,
    [Parameter(Mandatory)]
    [string]$IdentityFile,
    [string]$ControllerDirectory = $PSScriptRoot
)

$ErrorActionPreference = 'Stop'
$repository = 'macg4dave/TillyOS'
if (-not $RunId) {
    $recent = gh run list --repo $repository --workflow magneton-kernel.yml --branch main --limit 5 --json databaseId,status | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot check for a waiting kernel candidate' }
    foreach ($entry in @($recent | Where-Object status -In @('waiting', 'in_progress'))) {
        $pending = gh api "repos/$repository/actions/runs/$($entry.databaseId)/pending_deployments" | ConvertFrom-Json
        if ($LASTEXITCODE) { throw 'Cannot read pending deployments' }
        if ('magneton-hardware' -in @($pending | ForEach-Object { $_.environment.name })) {
            $RunId = [string]$entry.databaseId
            break
        }
    }
    if (-not $RunId -or (Test-Path (Join-Path $ControllerDirectory "../build/magneton-hardware/$RunId"))) { return }
}
$run = gh run view $RunId --repo $repository --json event,headBranch,workflowName | ConvertFrom-Json
if ($LASTEXITCODE -or $run.headBranch -ne 'main' -or $run.workflowName -ne 'Magneton kernel release' -or $run.event -eq 'pull_request') {
    throw 'Expected a Magneton kernel release run from main'
}
$approval = gh api "repos/$repository/actions/runs/$RunId/pending_deployments" | ConvertFrom-Json
if ($LASTEXITCODE -or 'magneton-hardware' -notin @($approval | ForEach-Object { $_.environment.name })) {
    throw 'The candidate must be waiting for hardware approval'
}

$root = Join-Path $ControllerDirectory "../build/magneton-hardware/$RunId"
if (Test-Path $root) { throw 'This run already has a local test directory. Inspect it before retrying.' }
New-Item -ItemType Directory -Path $root | Out-Null
$root = (Resolve-Path $root).Path
$source = Join-Path $root 'repository'
$candidate = Join-Path $root 'candidate'
gh run download $RunId --repo $repository --name magneton-test-apt --dir $source
if ($LASTEXITCODE) { throw 'Cannot download test APT repository' }
gh run download $RunId --repo $repository --name magneton-kernel-candidate --dir $candidate
if ($LASTEXITCODE) { throw 'Cannot download candidate manifest' }

$manifest = Join-Path $candidate 'SHA256SUMS'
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
    scp @connection -q $archive (Join-Path $ControllerDirectory 'magneton-device-test.sh') "${Device}:$remote/"
    if ($LASTEXITCODE) { throw 'Cannot copy the test repository to the device' }
    "Manifest SHA256: $((Get-FileHash $manifest).Hash)" | Set-Content $log
    $prepared = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh prepare $abi $remote/repository.tar $version"
    $code = $LASTEXITCODE
    $prepared | Tee-Object -FilePath $log -Append
    if ($code) { throw 'Upgrade or trial-slot preparation failed' }
    $previous = ($prepared | Where-Object { $_ -match '^previous_slot=' }) -replace '^previous_slot=', ''
    if ($previous -notmatch '^/dev/[A-Za-z0-9]+$') { throw 'Cannot identify the fallback slot' }
    Restart-Magneton
    $health = ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh health $abi"
    $code = $LASTEXITCODE
    $health | Tee-Object -FilePath $log -Append
    $slot = ($health | Where-Object { $_ -match '^boot_slot=' }) -replace '^boot_slot=', ''
    if ($code -or $slot -notmatch '^/dev/[A-Za-z0-9]+$' -or $slot -eq $previous) { throw 'Trial kernel failed its hardware or slot checks' }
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
    'Trial boot, driver checks and firmware fallback passed. Confirm speakers and microphone before approving.' | Tee-Object -FilePath $log -Append
} finally {
    if ($rollbackArmed) {
        ssh @connection $Device "sudo -n sh $remote/magneton-device-test.sh clear-rollback $abi"
    }
    ssh @connection $Device "rm -r -- $remote" 2>$null
}
