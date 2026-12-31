# Maintain the observed Explorer identity across a login trial.
# An unstable observation is sticky: later samples cannot repair the baseline.
function Update-LoginExplorerObservation {
    param([hashtable]$Observation, [object[]]$Processes)

    if ($Observation.status -eq 'unstable') { return }
    if ($Processes.Count -eq 0) {
        if ($Observation.status -eq 'single_observed') { $Observation.status = 'unstable' }
        return
    }
    if ($Processes.Count -ne 1) {
        $Observation.status = 'unstable'
        return
    }
    try {
        $processId = $Processes[0].Id
        $started = $Processes[0].StartTime.ToUniversalTime()
    } catch {
        # Explorer can exit between enumeration and reading its start time.
        $Observation.status = 'unstable'
        return
    }
    if ($Observation.status -eq 'not_observed') {
        $Observation.status = 'single_observed'
        $Observation.process_id = $processId
        $Observation.started_utc = $started
    } elseif ($Observation.process_id -ne $processId -or $Observation.started_utc -ne $started) {
        $Observation.status = 'unstable'
    }
}
