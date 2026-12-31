# Pure fixtures: no desktop, Windows services, startup entries or login changes.
#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'login-explorer-observation.ps1')

function New-Observation {
    @{ status = 'not_observed'; process_id = $null; started_utc = $null }
}
function Assert-Status($Observation, $Expected) {
    if ($Observation.status -ne $Expected) {
        throw "Expected $Expected, got $($Observation.status)"
    }
}

$first = [pscustomobject]@{ Id = 10; StartTime = [datetime]'2026-01-01T00:00:01Z' }
$replacement = [pscustomobject]@{ Id = 11; StartTime = $first.StartTime }
$reusedId = [pscustomobject]@{ Id = 10; StartTime = $first.StartTime.AddSeconds(1) }
$unreadable = [pscustomobject]@{ Id = 10; StartTime = $null }

# Explorer may not exist when the passive collector starts.
$state = New-Observation
Update-LoginExplorerObservation $state @()
Assert-Status $state 'not_observed'
Update-LoginExplorerObservation $state @($first)
Assert-Status $state 'single_observed'
Update-LoginExplorerObservation $state @($first)
Assert-Status $state 'single_observed'
if ($state.started_utc -ne $first.StartTime.ToUniversalTime()) { throw 'Incorrect Explorer baseline' }

# A disappearance, PID-only change, start-time-only change, or ambiguous sample
# cannot give a qualified Explorer baseline, even if later samples look normal.
foreach ($sample in @(@{ processes = @() }, @{ processes = @($replacement) },
        @{ processes = @($reusedId) }, @{ processes = @($first, $replacement) },
        @{ processes = @($unreadable) })) {
    $state = New-Observation
    Update-LoginExplorerObservation $state @($first)
    Update-LoginExplorerObservation $state $sample.processes
    Assert-Status $state 'unstable'
    Update-LoginExplorerObservation $state @($first)
    Assert-Status $state 'unstable'
}
$state = New-Observation
Update-LoginExplorerObservation $state @($first, $replacement)
Assert-Status $state 'unstable'

Write-Output 'Explorer observation fixtures passed.'
