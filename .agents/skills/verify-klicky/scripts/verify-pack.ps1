#Requires -Version 7.0
[CmdletBinding()]
param(
    [ValidateSet('Doctor', 'VerifyPack')]
    [string]$Mode = 'Doctor',
    [string]$Binary,
    [string]$EvidenceRoot = [IO.Path]::GetTempPath()
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not $IsWindows) { throw 'This journey requires the Windows validate-pack CLI.' }
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../../..'))
if (-not $Binary) { $Binary = Join-Path $repo 'target/debug/klicky.exe' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
$expectedVersion = [regex]::Match(
    (Get-Content -LiteralPath (Join-Path $repo 'Cargo.toml') -Raw),
    '(?m)^version = "([^"]+)"'
).Groups[1].Value

function Invoke-Klicky([string[]]$CliArgs) {
    $info = [Diagnostics.ProcessStartInfo]::new($Binary)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = [Text.Encoding]::UTF8
    $info.StandardErrorEncoding = [Text.Encoding]::UTF8
    foreach ($argument in $CliArgs) { $info.ArgumentList.Add($argument) }
    $process = [Diagnostics.Process]::new()
    $process.StartInfo = $info
    $started = $false
    try {
        if (-not $process.Start()) { throw 'Could not start Klicky' }
        $started = $true
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $timedOut = -not $process.WaitForExit(15000)
        if ($timedOut) {
            $process.Kill()
            if (-not $process.WaitForExit(5000)) { throw 'Owned CLI process did not exit' }
        }
        [pscustomobject]@{
            binary = $Binary
            arguments = $CliArgs
            exit_code = $process.ExitCode
            timed_out = $timedOut
            stdout = $stdout.GetAwaiter().GetResult()
            stderr = $stderr.GetAwaiter().GetResult()
        }
    }
    finally {
        if ($started -and -not $process.HasExited) {
            $process.Kill()
            $process.WaitForExit()
        }
        $process.Dispose()
    }
}

function Get-ConfigSnapshot {
    $local = [Environment]::GetFolderPath('LocalApplicationData')
    foreach ($path in @(
        (Join-Path $local 'Klicky/config.toml'),
        (Join-Path $local 'Packages/MuneerAlam.Klicky_zj8ab2whxa2g0/LocalCache/Local/Klicky/config.toml')
    )) {
        [pscustomobject]@{
            path = $path
            exists = (Test-Path -LiteralPath $path -PathType Leaf)
            sha256 = if (Test-Path -LiteralPath $path -PathType Leaf) {
                (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
            } else { $null }
        }
    }
}

function Get-PackSnapshot([string]$Path) {
    @(Get-ChildItem -LiteralPath $Path -File | Sort-Object Name | ForEach-Object {
        [pscustomobject]@{ name = $_.Name; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
    }) | ConvertTo-Json -Compress
}

function Assert-That([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

$commands = [Collections.Generic.List[object]]::new()
function Test-Doctor {
    $version = Invoke-Klicky @('--version')
    $commands.Add($version)
    Assert-That (-not $version.timed_out -and $version.exit_code -eq 0 -and $version.stdout.Trim() -eq "klicky $expectedVersion") 'Version does not match Cargo.toml'
    $help = Invoke-Klicky @('validate-pack', '--help')
    $commands.Add($help)
    Assert-That (-not $help.timed_out -and $help.exit_code -eq 0 -and $help.stdout.Contains('validate-pack <DIRECTORY>')) 'Build lacks validate-pack'
    [pscustomobject]@{
        binary = $Binary
        sha256 = (Get-FileHash -LiteralPath $Binary -Algorithm SHA256).Hash
        version = $version.stdout.Trim()
    }
}

if ($Mode -eq 'Doctor') {
    Test-Doctor | ConvertTo-Json
    exit 0
}

$evidenceParent = [IO.Path]::GetFullPath($EvidenceRoot)
Assert-That (-not ($evidenceParent.Equals($repo, [StringComparison]::OrdinalIgnoreCase) -or $evidenceParent.StartsWith($repo + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase))) 'Evidence must be outside the checkout'
$runId = [guid]::NewGuid().ToString('N')
$evidence = Join-Path $evidenceParent "klicky-verification-$runId"
$scratch = Join-Path ([IO.Path]::GetTempPath()) "klicky-verification-scratch-$runId"
New-Item -ItemType Directory -Path $evidence -ErrorAction Stop | Out-Null
$report = [ordered]@{
    feature = 'pack-validate'
    entry_point = 'Windows public CLI validate-pack'
    started_utc = [DateTime]::UtcNow.ToString('o')
    source_revision = $null
    tree_status = @()
    doctor = $null
    commands = $commands
    config_before = $null
    config_after = $null
    fixture_observations = [Collections.Generic.List[object]]::new()
    scratch = $scratch
    cleanup_complete = $false
    passed = $false
    error = $null
}
$failure = $null
$scratchCreated = $false
try {
    $report.source_revision = (& git -C $repo rev-parse HEAD | Out-String).Trim()
    $report.tree_status = @(& git -C $repo status --porcelain=v1)
    $report.config_before = @(Get-ConfigSnapshot)
    $report.doctor = Test-Doctor
    New-Item -ItemType Directory -Path $scratch -ErrorAction Stop | Out-Null
    $scratchCreated = $true
    $pack = Join-Path $scratch 'Mój pack ♪'
    New-Item -ItemType Directory -Path $pack | Out-Null
    foreach ($file in @('config.json', 'sound.ogg')) {
        Copy-Item -LiteralPath (Join-Path $repo "sounds/cherrymx-black-abs/$file") -Destination $pack
    }
    foreach ($case in @('valid', 'malformed-json', 'missing-directory')) {
        if ($case -eq 'malformed-json') { [IO.File]::WriteAllText((Join-Path $pack 'config.json'), '{not json') }
        $before = Get-PackSnapshot $pack
        $directory = if ($case -eq 'missing-directory') { Join-Path $scratch 'absent' } else { $pack }
        $result = Invoke-Klicky @('validate-pack', $directory)
        $commands.Add($result)
        $after = Get-PackSnapshot $pack
        $report.fixture_observations.Add([pscustomobject]@{ case = $case; before = $before; after = $after })
        Assert-That (-not $result.timed_out) "$case timed out"
        Assert-That ($before -ceq $after) "$case modified the pack"
        if ($case -eq 'valid') {
            Assert-That ($result.exit_code -eq 0 -and $result.stdout.Contains("Sound pack is valid: $directory") -and $result.stderr -eq '') 'Valid pack was rejected'
        } else {
            $expected = if ($case -eq 'missing-directory') { 'is not a directory' } else { 'is not valid' }
            Assert-That ($result.exit_code -ne 0 -and $result.stdout -eq '' -and $result.stderr.Contains($expected)) "$case did not fail as expected"
        }
    }
    $report.passed = $true
}
catch {
    $failure = $_
    $report.error = $_.Exception.Message
}
finally {
    try {
        if ($null -ne $report.config_before) {
            $report.config_after = @(Get-ConfigSnapshot)
            Assert-That (($report.config_before | ConvertTo-Json -Compress) -ceq ($report.config_after | ConvertTo-Json -Compress)) 'Observed config changed during validation'
        }
    } catch { $failure = $_; $report.error = $_.Exception.Message; $report.passed = $false }
    try {
        # Delete only this run's exact, verified absolute scratch path.
        $expectedScratch = [IO.Path]::GetFullPath((Join-Path ([IO.Path]::GetTempPath()) "klicky-verification-scratch-$runId"))
        Assert-That ([IO.Path]::GetFullPath($scratch) -ceq $expectedScratch) 'Scratch cleanup path mismatch'
        if ($scratchCreated -and (Test-Path -LiteralPath $scratch)) { Remove-Item -LiteralPath $scratch -Recurse -Force }
        $report.cleanup_complete = -not (Test-Path -LiteralPath $scratch)
        Assert-That $report.cleanup_complete 'Scratch cleanup failed'
    } catch { $failure = $_; $report.error = $_.Exception.Message; $report.passed = $false }
    $report.finished_utc = [DateTime]::UtcNow.ToString('o')
    $report | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $evidence 'evidence.json') -Encoding utf8
    $transcript = ($commands | ForEach-Object { $_ | ConvertTo-Json -Depth 4 } | Out-String)
    if ($report.error) { $transcript += "ERROR: $($report.error)`n" }
    [IO.File]::WriteAllText((Join-Path $evidence 'transcript.txt'), $transcript)
    Write-Output "Evidence: $evidence"
}
Assert-That ((Test-Path -LiteralPath (Join-Path $evidence 'evidence.json')) -and (Test-Path -LiteralPath (Join-Path $evidence 'transcript.txt'))) 'Evidence did not survive cleanup'
if ($failure) { throw $failure }
Write-Output 'PASS pack-validate: valid, malformed JSON, missing directory; fixtures unchanged; cleanup complete; evidence retained.'
