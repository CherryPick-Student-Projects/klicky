param(
    [Parameter(Mandatory)]
    [string] $CompilerPath
)

$ErrorActionPreference = 'Stop'
$compiler = (Resolve-Path -LiteralPath $CompilerPath).Path
$source = Get-Content -Raw -LiteralPath "$PSScriptRoot/../packaging/windows/installer.iss"
$constants = [regex]::Match($source, '(?ms)^  EnvironmentKey = .*?(?=^type\r?$)').Value
$native = [regex]::Match($source, '(?ms)^function RegOpenKeyExW.*?(?=^function AttributesIfPresent)').Value
$helpers = [regex]::Match($source, '(?ms)^function NormalizePathEntry.*?(?=^function OfferLaunch)').Value
if (!$constants -or !$native -or !$helpers) { throw 'Could not find the installer PATH helpers.' }

$id = [guid]::NewGuid().ToString('N')
$key = "Software\KlickyPathTest-$id"
$temp = Join-Path ([IO.Path]::GetTempPath()) "KlickyPathTest-$id"
$constants = $constants.Replace("'Environment'", "'$key\Environment'").Replace("'Software\Klicky\Installer'", "'$key\Receipt'")
$helpers = $helpers.Replace("ExpandConstant('{localappdata}')", "'C:\Private'").Replace("ExpandConstant('{app}')", "'C:\Private\Klicky'").Replace("RegDeleteKeyIfEmpty(HKCU, 'Software\Klicky');", '')
# Observe notification ordering without broadcasting a private fixture's PATH.
$helpers = $helpers.Replace("SendMessageTimeoutW(`$FFFF, `$001A, 0, 'Environment', `$0002, 1000, Response);", 'RecordPathNotification;')
$guard = 'CheckUserPathSnapshot(Path, Kind);'
if ([regex]::Matches($helpers, [regex]::Escape($guard)).Count -ne 2) {
    throw 'Expected snapshot checks immediately before install and removal mutations.'
}
# Inject the external mutation after the snapshot, just before the new guard.
$helpers = $helpers.Replace($guard, "InjectPathEdit; $guard")
$harness = @'
[Setup]
AppName=Klicky PATH regression test
AppVersion=1.0
DefaultDirName={tmp}\KlickyPathTest
CreateAppDir=no
Uninstallable=no
PrivilegesRequired=lowest
SetupArchitecture=x64
OutputBaseFilename=path-test

[Code]
const
__CONSTANTS__
  TestEntry = 'C:\Private\Klicky';
var
  PathAddedNow: Boolean;
  EditText: String;
  EditKind: LongWord;
  Notifications: Integer;
  NotifiedPath: String;
  NotifiedKind: LongWord;

__NATIVE__

procedure InjectPathEdit;
begin
  case EditKind of
    RegSz: RegWriteStringValue(HKCU, EnvironmentKey, PathValueName, EditText);
    RegExpandSz: RegWriteExpandStringValue(HKCU, EnvironmentKey, PathValueName, EditText);
  end;
  EditKind := 0;
end;

procedure RecordPathNotification; forward;

__HELPERS__

procedure RecordPathNotification;
begin
  Notifications := Notifications + 1;
  ReadUserPath(NotifiedPath);
  NotifiedKind := UserPathKind;
end;

procedure AssertTrue(Condition: Boolean; const Message: String);
begin
  if not Condition then RaiseException(Message);
end;

procedure ExpectPath(const Value: String; Kind: LongWord);
var
  Actual: String;
begin
  ReadUserPath(Actual);
  Log('PATH = [' + Actual + '], kind ' + IntToStr(UserPathKind));
  AssertTrue(UserPathIs(Value, Kind), 'Unexpected PATH. Expected ' + Value + ', kind ' + IntToStr(Kind));
end;

procedure ExpectReceipt(Present: Boolean);
begin
  AssertTrue(RegValueExists(HKCU, PathStateKey, PathStateValue) = Present, 'Unexpected PATH receipt.');
end;

procedure ExpectConflict(Install: Boolean);
var
  Conflict: Boolean;
begin
  Conflict := False;
  try
    if Install then AddUserPath else RemoveUserPath;
  except
    Conflict := Pos('The user PATH changed', GetExceptionMessage) = 1;
  end;
  AssertTrue(Conflict, 'Expected concurrent edit to stop the operation.');
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step <> ssPostInstall then Exit;

  ExpectPath('', 0);
  AddUserPath;
  ExpectPath(TestEntry, RegExpandSz);
  AssertTrue(Notifications = 0, 'Install must retain Inno notification timing.');
  AddUserPath;
  ExpectPath(TestEntry, RegExpandSz);
  RemoveUserPath;
  ExpectPath('', 0);
  AssertTrue((Notifications = 1) and (NotifiedKind = 0) and (NotifiedPath = ''), 'Removal notification must follow the PATH mutation.');
  ExpectReceipt(False);

  WriteUserPath('A;' + Lowercase(TestEntry) + '\', RegSz);
  AddUserPath;
  ExpectReceipt(False);
  RemoveUserPath;
  ExpectPath('A;' + Lowercase(TestEntry) + '\', RegSz);

  WriteUserPath('%LOCALAPPDATA%\Klicky', RegSz);
  AddUserPath;
  ExpectPath('%LOCALAPPDATA%\Klicky;' + TestEntry, RegSz);
  ExpectReceipt(True);
  RemoveUserPath;
  ExpectPath('%LOCALAPPDATA%\Klicky', RegSz);
  WriteUserPath('%LOCALAPPDATA%\Klicky', RegExpandSz);
  AddUserPath;
  ExpectPath('%LOCALAPPDATA%\Klicky', RegExpandSz);
  ExpectReceipt(False);

  WriteUserPath('A;;', RegExpandSz);
  AddUserPath;
  WriteUserPath('A;;' + TestEntry + ';B', RegExpandSz);
  RemoveUserPath;
  ExpectPath('A;;;B', RegExpandSz);

  RegDeleteValue(HKCU, EnvironmentKey, PathValueName);
  WriteUserPath('A', RegSz);
  EditKind := RegSz;
  EditText := 'A;B';
  ExpectConflict(True);
  ExpectPath('A;B', RegSz);
  ExpectReceipt(False);
  AddUserPath;
  ExpectPath('A;B;' + TestEntry, RegSz);
  RemoveUserPath;
  ExpectPath('A;B', RegSz);

  WriteUserPath('A', RegSz);
  AddUserPath;
  EditKind := RegSz;
  EditText := 'A;' + TestEntry + ';B';
  ExpectConflict(False);
  ExpectPath(EditText, RegSz);
  ExpectReceipt(True);
  RemoveUserPath;
  ExpectPath('A;B', RegSz);
  ExpectReceipt(False);

  WriteUserPath('A', RegSz);
  EditKind := RegExpandSz;
  EditText := 'A';
  ExpectConflict(True);
  ExpectPath('A', RegExpandSz);
  ExpectReceipt(False);

  RegDeleteValue(HKCU, EnvironmentKey, PathValueName);
  AddUserPath;
  EditKind := RegExpandSz;
  EditText := TestEntry + ';B';
  ExpectConflict(False);
  ExpectPath(EditText, RegExpandSz);
  ExpectReceipt(True);
  RemoveUserPath;
  ExpectPath(';B', RegExpandSz);
  ExpectReceipt(False);

  Log('Klicky PATH regression cases passed.');
end;
'@
$harness = $harness.Replace('__CONSTANTS__', $constants).Replace('__NATIVE__', $native).Replace('__HELPERS__', $helpers)
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    $script = Join-Path $temp 'path-test.iss'
    $log = Join-Path $temp 'path-test.log'
    Set-Content -LiteralPath $script -Value $harness -Encoding utf8BOM
    & $compiler /Qp "/O$temp" $script
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile the PATH regression test.' }

    $process = Start-Process -FilePath (Join-Path $temp 'path-test.exe') -WindowStyle Hidden -PassThru -Wait -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=""$log"""
    )
    if ($process.ExitCode -ne 0 -or !(Select-String -Quiet -LiteralPath $log -SimpleMatch 'Klicky PATH regression cases passed.')) {
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log | Select-Object -Last 40 }
        throw 'The PATH regression test failed.'
    }
    Write-Output 'Klicky PATH regression cases passed (private HKCU namespace).'
} finally {
    $testKey = "HKCU:\$key"
    if (Test-Path -LiteralPath $testKey) {
        $resolved = (Resolve-Path -LiteralPath $testKey).ProviderPath
        if ($resolved -eq "HKEY_CURRENT_USER\$key") { Remove-Item -LiteralPath $testKey -Recurse -Force }
    }
    $resolved = (Resolve-Path -LiteralPath $temp).ProviderPath
    if ($resolved -eq $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
}
