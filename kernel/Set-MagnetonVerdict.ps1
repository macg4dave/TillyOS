param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[0-9]+$')]
    [string]$RunId,
    [Parameter(Mandatory)]
    [ValidateSet('Pass', 'Fail')]
    [string]$Verdict,
    [switch]$Deploy
)

$ErrorActionPreference = 'Stop'
if ($Deploy -and $Verdict -ne 'Pass') { throw 'A failing candidate cannot be deployed' }
$repository = 'macg4dave/TillyOS'
$run = gh api "repos/$repository/actions/runs/$RunId" | ConvertFrom-Json
if ($LASTEXITCODE -or $run.head_branch -ne 'main' -or $run.path -ne '.github/workflows/magneton-kernel.yml' -or $run.event -eq 'pull_request') {
    throw 'Expected a Magneton kernel release run from main'
}
$pending = gh api "repos/$repository/actions/runs/$RunId/pending_deployments" | ConvertFrom-Json
$gate = @($pending | Where-Object { $_.environment.name -eq 'magneton-hardware' -and $_.current_user_can_approve })
if ($LASTEXITCODE -or $gate.Count -ne 1) { throw 'The candidate is not waiting for review by this account' }

$state = 'failure'
$description = 'Physical hardware test failed'
if ($Verdict -eq 'Pass') {
    $root = Join-Path $PSScriptRoot "../build/magneton-hardware/$RunId/attempt-$($run.run_attempt)"
    $resultPath = Join-Path $root 'result.json'
    if (-not (Test-Path $resultPath)) { throw 'Run the local hardware test before recording a pass' }
    $result = Get-Content -LiteralPath $resultPath -Raw | ConvertFrom-Json
    if ($result.automated -ne 'pass' -or $result.run_id -ne $RunId -or
        $result.run_attempt -ne $run.run_attempt -or $result.head_sha -ne $run.head_sha -or
        $result.manifest_sha256 -notmatch '^[a-f0-9]{64}$') {
        throw 'There is no passing local hardware report for this candidate attempt'
    }
    $state = 'success'
    $description = "Hardware passed $($result.manifest_sha256)"
}

$status = @{
    state = $state
    context = "magneton-hardware/$RunId/$($run.run_attempt)"
    description = $description
    target_url = $run.html_url
}
$status | ConvertTo-Json -Compress | gh api --method POST "repos/$repository/statuses/$($run.head_sha)" --input - --jq .state
if ($LASTEXITCODE) { throw 'GitHub did not record the candidate verdict' }

if ($Deploy -or $Verdict -eq 'Fail') {
    $decision = if ($Deploy) { 'approved' } else { 'rejected' }
    @{
        environment_ids = @($gate[0].environment.id)
        state = $decision
        comment = $description
    } | ConvertTo-Json -Compress | gh api --method POST "repos/$repository/actions/runs/$RunId/pending_deployments" --input - | Out-Null
    if ($LASTEXITCODE) { throw 'GitHub did not process the deployment decision' }
    "GitHub deployment $decision for run $RunId."
}
