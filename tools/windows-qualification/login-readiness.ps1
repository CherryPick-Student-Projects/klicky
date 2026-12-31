# Read-only collector for a single, explicitly arranged Windows sign-in trial.
# Requires -Executable to point to the standalone CLI paired with the desktop executable.
# All timestamps are UTC. This script does not register a startup entry or start the desktop.
#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][ValidateSet('shortcut', 'logon-task')][string]$Route,
    [Parameter(Mandatory)][ValidateSet('idle', 'loaded')][string]$Condition,
    [Parameter(Mandatory)][string]$Output,
    [datetimeoffset]$SignInTime,
    [ValidateRange(10, 600)][int]$Seconds = 180,
    [ValidateRange(250, 5000)][int]$PollMs = 1000
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'The login readiness collector requires Windows.' }
. (Join-Path $PSScriptRoot 'login-explorer-observation.ps1')
$session = [Diagnostics.Process]::GetCurrentProcess().SessionId
if ($session -eq 0) { throw 'Use the current user''s interactive Windows session.' }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run the collector without elevation.'
}
$cli = (Get-Item -LiteralPath $Executable).FullName
$desktop = (Get-Item -LiteralPath (Join-Path (Split-Path -Parent $cli) 'klicky-desktop.exe')).FullName
if ([IO.Path]::GetFileName($cli) -ine 'klicky.exe') { throw 'Pass the standalone klicky.exe CLI.' }
$destination = [IO.Path]::GetFullPath($Output)
$checkout = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path.TrimEnd('\', '/') + '\'
if ($destination.StartsWith($checkout, [StringComparison]::OrdinalIgnoreCase) -and
    -not $destination.StartsWith($checkout + 'target\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Store machine-specific trial files outside the checkout or under target/.'
}
if (Test-Path -LiteralPath $destination) { throw 'Choose a new output file for each trial.' }
if (-not (Test-Path -LiteralPath (Split-Path -Parent $destination) -PathType Container)) {
    throw 'Create the output directory before the trial.'
}

function Get-SessionProcess([string]$Name) {
    Get-Process -Name $Name -ErrorAction SilentlyContinue | Where-Object SessionId -eq $session
}

function Read-Diagnostics([int]$TimeoutMs) {
    $info = [Diagnostics.ProcessStartInfo]::new($cli)
    [void]$info.ArgumentList.Add('diagnostics')
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($info)
    try {
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $null = $process.StandardError.ReadToEndAsync()
        if (-not $process.WaitForExit($TimeoutMs)) {
            try { $process.Kill() } catch [InvalidOperationException] {}
            return @{ outcome = 'timeout' }
        }
        if ($process.ExitCode -ne 0) { return @{ outcome = 'unavailable' } }
        try {
            $reply = $stdout.GetAwaiter().GetResult() | ConvertFrom-Json -ErrorAction Stop
            $processId = [int]$reply.process_id
        } catch {
            return @{ outcome = 'invalid_reply' }
        }
        $engine = Get-Process -Id $processId -ErrorAction SilentlyContinue
        if (-not $engine -or $engine.SessionId -ne $session -or $engine.Path -ine $desktop) {
            return @{ outcome = 'unexpected_instance' }
        }
        if ($reply.snapshot.state -notin @('starting', 'ready', 'paused', 'waiting_for_audio', 'recovering', 'failed', 'stopping')) {
            return @{ outcome = 'invalid_reply' }
        }
        return @{
            outcome = $reply.snapshot.state
            instance = "$($processId):$($reply.process_creation_time)"
        }
    } finally {
        $process.Dispose()
    }
}

$started = [datetimeoffset]::UtcNow
if ($PSBoundParameters.ContainsKey('SignInTime') -and $SignInTime -gt $started) {
    throw 'The recorded sign-in timestamp cannot be later than the collector start.'
}
$explorer = @{ status = 'not_observed'; process_id = $null; started_utc = $null }
$firstDesktop = $null
$firstReply = $null
$audioServiceRunning = $null
$lastVerifiedNotReady = $null
$ready = $null
$instances = [Collections.Generic.HashSet[string]]::new()
$maxConcurrent = 0
$outcomes = @{}
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    Update-LoginExplorerObservation $explorer @(Get-SessionProcess 'explorer')
    if (-not $audioServiceRunning) {
        $audioService = Get-Service -Name Audiosrv -ErrorAction SilentlyContinue
        if ($audioService.Status -eq 'Running') { $audioServiceRunning = [datetimeoffset]::UtcNow }
    }
    $desktopProcesses = @(Get-SessionProcess 'klicky-desktop' | Where-Object Path -ieq $desktop)
    $maxConcurrent = [Math]::Max($maxConcurrent, $desktopProcesses.Count)
    if (-not $firstDesktop -and $desktopProcesses.Count) {
        $firstDesktop = ($desktopProcesses | Sort-Object StartTime | Select-Object -First 1).StartTime.ToUniversalTime()
    }
    if ($desktopProcesses.Count) {
        $requestStart = [datetimeoffset]::UtcNow
        $remainingMs = [int]($Seconds * 1000 - $clock.ElapsedMilliseconds)
        if ($remainingMs -le 0) { break }
        $result = Read-Diagnostics ([Math]::Min($remainingMs, [Math]::Min($PollMs, 1500)))
        $observed = [datetimeoffset]::UtcNow
        $outcomes[$result.outcome] = 1 + [int]$outcomes[$result.outcome]
        if ($result.instance) {
            [void]$instances.Add($result.instance)
            if (-not $firstReply) { $firstReply = $observed }
            if ($result.outcome -eq 'ready' -and -not $ready) {
                # The reply describes a moment between request start and receipt.
                # A previous not-ready request start is a conservative lower bound.
                $lower = if ($lastVerifiedNotReady -and $lastVerifiedNotReady.instance -eq $result.instance) {
                    $lastVerifiedNotReady.request_started_utc
                }
                $ready = @{
                    instance = $result.instance
                    prior_not_ready_request_started_utc = $lower
                    request_started_utc = $requestStart
                    observed_utc = $observed
                }
            } elseif ($result.outcome -ne 'ready') {
                $lastVerifiedNotReady = @{ instance = $result.instance; request_started_utc = $requestStart }
            }
        }
    }
    $remainingMs = [int]($Seconds * 1000 - $clock.ElapsedMilliseconds)
    if ($remainingMs -gt 0) { Start-Sleep -Milliseconds ([Math]::Min($PollMs, $remainingMs)) }
}

# Sample the end of the polling window, including after the final sleep.
Update-LoginExplorerObservation $explorer @(Get-SessionProcess 'explorer')
$finished = [datetimeoffset]::UtcNow

$trial = [ordered]@{
    schema_version = 2
    route = $Route
    condition = $Condition
    windows_version = [Environment]::OSVersion.Version.ToString()
    cli_sha256 = (Get-FileHash -LiteralPath $cli -Algorithm SHA256).Hash
    desktop_sha256 = (Get-FileHash -LiteralPath $desktop -Algorithm SHA256).Hash
    sign_in_utc = if ($PSBoundParameters.ContainsKey('SignInTime')) { $SignInTime.ToUniversalTime() }
    explorer_status = $explorer.status
    explorer_started_utc = if ($explorer.status -eq 'single_observed') { $explorer.started_utc }
    collector_started_utc = $started
    collector_finished_utc = $finished
    first_observed_desktop_started_utc = $firstDesktop
    first_diagnostics_reply_utc = $firstReply
    first_observed_windows_audio_service_running_utc = $audioServiceRunning
    first_engine_ready = $ready
    poll_wait_ms = $PollMs
    observation_seconds = $Seconds
    max_observed_concurrent_desktop_processes = $maxConcurrent
    verified_instance_count = $instances.Count
    diagnostics_outcomes = $outcomes
}
$file = [IO.File]::Open($destination, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
try {
    $bytes = [Text.Encoding]::UTF8.GetBytes(($trial | ConvertTo-Json -Depth 6) + [Environment]::NewLine)
    $file.Write($bytes, 0, $bytes.Length)
} finally {
    $file.Dispose()
}
Write-Output "Saved one trial to $destination"
