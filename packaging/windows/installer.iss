; Windows 11 x64 per-user installer. Build through the PowerShell wrapper.
#ifndef PayloadDirectory
  #error PayloadDirectory is required
#endif
#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef SourceRevision
  #error SourceRevision is required
#endif
#if Len(PayloadDirectory) == 0
  #error Empty payload directory is forbidden
#endif
#if !FileExists(PayloadDirectory + "\INSTALLER-IDENTITY.ini")
  #error The payload must include its generated installer identity
#endif
#define KlickyAppId "{B8E55779-4EDB-4D8F-962D-10460EC7C230}"

[Setup]
AppId={{B8E55779-4EDB-4D8F-962D-10460EC7C230}
AppName=Klicky
AppVersion={#AppVersion}
AppVerName=Klicky {#AppVersion}
AppPublisher=Muneer Alam
AppPublisherURL=https://github.com/Muneer320/klicky
AppSupportURL=https://github.com/Muneer320/klicky/issues
AppUpdatesURL=https://github.com/Muneer320/klicky/releases
AppComments=Mechanical keyboard sounds for your desktop. Unsigned Windows build.
DefaultDirName={localappdata}\Programs\Klicky
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=no
UsePreviousTasks=no
PrivilegesRequired=lowest
SetupArchitecture=x64
ArchitecturesAllowed=x64os
MinVersion=10.0.22000
SetupIconFile=klicky.ico
UninstallDisplayIcon={app}\klicky-desktop.exe
UninstallDisplayName=Klicky
UninstallLogMode=append
ChangesEnvironment=yes
CloseApplications=no
RestartApplications=no
RestartIfNeededByRun=no
AlwaysRestart=no
AllowCancelDuringInstall=no
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputBaseFilename=klicky-{#AppVersion}-windows-x64-setup
VersionInfoVersion={#AppVersion}.0
VersionInfoProductTextVersion={#AppVersion}
VersionInfoDescription=Klicky installer
VersionInfoOriginalFileName=klicky-setup.exe
SignedUninstaller=no

[Languages]
Name: english; MessagesFile: compiler:Default.isl

[Tasks]
Name: startup; Description: "Start Klicky when I sign in (Windows may independently disable this)"; Flags: unchecked; Check: FreshInstall

[Files]
Source: "{#PayloadDirectory}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\Klicky"; Filename: "{app}\klicky-desktop.exe"; Parameters: "--paused"; WorkingDir: "{app}"; Check: CreateStartShortcut

[Run]
Filename: "{app}\klicky-desktop.exe"; Parameters: "--paused"; Description: "Open Klicky paused"; Flags: postinstall nowait skipifsilent unchecked; Check: OfferLaunch

[Code]
const
  MarkerName = '.klicky.bundle.lock';
  IdentityName = 'INSTALLER-IDENTITY.ini';
  GenericReadWrite = $C0000000;
  OpenAlways = 4;
  OpenReparsePoint = $00200000;
  ReparsePoint = $400;
  DirectoryAttribute = $10;
  InvalidAttributes = $FFFFFFFF;
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#KlickyAppId}_is1';
  EnvironmentKey = 'Environment';
  PathValueName = 'Path';
  PathStateKey = 'Software\Klicky\Installer';
  PathStateValue = 'PathEntry';
  PathSeparatorValue = 'PathSeparator';
  PathOriginalValue = 'PathOriginal';
  RegSz = 1;
  RegExpandSz = 2;
type
  TNativeFindData = record
    Attributes: LongWord;
    CreationTime, LastAccessTime, LastWriteTime: TFileTime;
    SizeHigh, SizeLow, Reserved0, Reserved1: LongWord;
    Name: array[0..259] of Word;
    AlternateName: array[0..13] of Word;
  end;
var
  BundleHandle: THandle;
  Prepared, Committed, WasRunning, WasPaused, HadInstall, RemovalStarted, PostInstallWarning: Boolean;
  BackupDirectory: String;
  BackupFiles, BackupHashes: TStringList;
  BackupBytes: Int64;
  SnapshotEntries: Integer;
  HadUninstallKey: Boolean;
  UninstallKeyHash: String;
  HadStartShortcut: Boolean;
  StartShortcutHash: String;
  OfflineRecovery: Boolean;
  PathAddedNow: Boolean;

function CreateFileW(Name: String; Access, Share: LongWord; Security: NativeUInt;
  Disposition, Flags: LongWord; Template: THandle): THandle;
  external 'CreateFileW@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';
function GetFileAttributesW(Name: String): LongWord;
  external 'GetFileAttributesW@kernel32.dll stdcall';
function GetFileSize(Handle: THandle; var High: LongWord): LongWord;
  external 'GetFileSize@kernel32.dll stdcall';
function CreateDirectoryW(Name: String; Security: NativeUInt): Boolean;
  external 'CreateDirectoryW@kernel32.dll stdcall';
function NativeFindFirst(Name: String; var Data: TNativeFindData): THandle;
  external 'FindFirstFileW@kernel32.dll stdcall';
function NativeFindNext(Handle: THandle; var Data: TNativeFindData): Boolean;
  external 'FindNextFileW@kernel32.dll stdcall';

function RegOpenKeyExW(Key: NativeUInt; SubKey: String; Options, Sam: LongWord; var Opened: NativeUInt): LongInt;
  external 'RegOpenKeyExW@advapi32.dll stdcall';
function RegQueryValueExW(Key: NativeUInt; Name: String; Reserved: LongWord; var Kind: LongWord;
  Data, Size: NativeUInt): LongInt;
  external 'RegQueryValueExW@advapi32.dll stdcall';
function RegCloseKey(Key: NativeUInt): LongInt;
  external 'RegCloseKey@advapi32.dll stdcall';

function SendMessageTimeoutW(Window: NativeUInt; Message: LongWord; WParam: NativeUInt;
  LParam: String; Flags, Timeout: LongWord; var Response: NativeUInt): NativeUInt;
  external 'SendMessageTimeoutW@user32.dll stdcall';

function AttributesIfPresent(const Path: String): LongWord;
var
  Error: Integer;
begin
  Result := GetFileAttributesW(Path);
  if Result = InvalidAttributes then begin
    Error := DLLGetLastError;
    if (Error <> 2) and (Error <> 3) then
      RaiseException('Cannot inspect the managed path: ' + SysErrorMessage(Error));
  end;
end;

procedure CopyFindData(const Data: TNativeFindData; var Found: TFindRec);
var
  I: Integer;
begin
  Found.Name := '';
  for I := 0 to 259 do begin
    if Data.Name[I] = 0 then Break;
    Found.Name := Found.Name + Chr(Data.Name[I]);
  end;
  Found.Attributes := Data.Attributes;
  Found.SizeHigh := Data.SizeHigh;
  Found.SizeLow := Data.SizeLow;
end;

function FindFirstChecked(const Pattern: String; var Found: TFindRec): Boolean;
var
  Data: TNativeFindData;
  Error: Integer;
begin
  Found.FindHandle := NativeFindFirst(Pattern, Data);
  if Found.FindHandle = THandle(-1) then begin
    Error := DLLGetLastError;
    Found.FindHandle := 0;
    if (Error <> 2) and (Error <> 18) then
      RaiseException('Cannot enumerate the managed folder: ' + SysErrorMessage(Error));
    Result := False;
  end else begin
    CopyFindData(Data, Found);
    Result := True;
  end;
end;

function FindNextChecked(var Found: TFindRec): Boolean;
var
  Data: TNativeFindData;
  Error: Integer;
begin
  Result := NativeFindNext(Found.FindHandle, Data);
  if Result then CopyFindData(Data, Found)
  else begin
    Error := DLLGetLastError;
    if Error <> 18 then RaiseException('The managed folder scan failed: ' + SysErrorMessage(Error));
  end;
end;

function CreateStartShortcut: Boolean;
begin
  { Existing entries need no rewrite: the target path is stable across upgrades.
    Skipping them also keeps Inno rollback from deleting a prior shortcut. }
  Result := AttributesIfPresent(ExpandConstant('{userprograms}\Klicky.lnk')) = InvalidAttributes;
end;

function FreshInstall: Boolean;
begin
  Result := not FileExists(ExpandConstant('{localappdata}\Programs\Klicky\') + IdentityName);
end;

procedure CheckPath(const Path: String; Directory: Boolean);
var
  Attributes: LongWord;
begin
  Attributes := AttributesIfPresent(Path);
  if (Attributes = InvalidAttributes) or ((Attributes and ReparsePoint) <> 0) or
     (((Attributes and DirectoryAttribute) <> 0) <> Directory) then
    RaiseException('Klicky requires an ordinary local path: ' + Path);
end;

procedure CheckParents(Path: String);
begin
  while Length(Path) > 3 do begin
    if AttributesIfPresent(Path) <> InvalidAttributes then CheckPath(Path, True);
    Path := ExtractFileDir(Path);
  end;
end;

procedure CheckInstallLocation;
var
  Path: String;
begin
  Path := ExpandConstant('{app}');
  if (Length(Path) < 3) or (Path[2] <> ':') or
     (CompareText(RemoveBackslashUnlessRoot(Path), ExpandConstant('{localappdata}\Programs\Klicky')) <> 0) then
    RaiseException('Klicky installs only in the current user''s local Programs\Klicky folder. Custom or network install locations are not supported.');
  CheckParents(Path);
end;

procedure UnlockBundle;
begin
  if BundleHandle <> 0 then begin
    CloseHandle(BundleHandle);
    BundleHandle := 0;
  end;
end;

procedure LockBundle;
var
  Marker: String;
  High, Low: LongWord;
begin
  Marker := AddBackslash(ExpandConstant('{app}')) + MarkerName;
  BundleHandle := CreateFileW(Marker, GenericReadWrite, 0, 0, OpenAlways, OpenReparsePoint, 0);
  if BundleHandle = THandle(-1) then begin
    BundleHandle := 0;
    RaiseException('Another Klicky process or installer is using this bundle. Close Klicky in every signed-in session and retry. No process will be forced to close.');
  end;
  try
    CheckPath(Marker, False);
    High := 0;
    Low := GetFileSize(BundleHandle, High);
    if (Low <> 0) or (High <> 0) then RaiseException('The Klicky bundle ownership marker must be empty.');
  except
    UnlockBundle;
    RaiseException(GetExceptionMessage);
  end;
end;

function RunControl(const Arguments: String; RequireReceipt: Boolean): String;
var
  Code, I: Integer;
  Output: TExecOutput;
begin
  if not ExecAndCaptureOutput(ExpandConstant('{app}\klicky.exe'), Arguments,
       ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code, Output) then
    RaiseException('Could not run Klicky preparation: ' + SysErrorMessage(Code));
  if (Code <> 0) or Output.Error or (RequireReceipt and (GetArrayLength(Output.StdOut) <> 1)) then begin
    Log('Klicky hook exit=' + IntToStr(Code) + ', stdout lines=' + IntToStr(GetArrayLength(Output.StdOut)));
    for I := 0 to GetArrayLength(Output.StdOut) - 1 do
      if I < 16 then Log(Output.StdOut[I]);
    for I := 0 to GetArrayLength(Output.StdErr) - 1 do
      if I < 16 then Log(Output.StdErr[I]);
    RaiseException('Klicky could not confirm safe preparation. Close this bundle and retry. See the installer log for details.');
  end;
  Result := '';
  if RequireReceipt then Result := Trim(Output.StdOut[0]);
end;

function CheckIdentity: Boolean;
var
  Identity, Expected, OldVersion: String;
  OldPacked, NewPacked: Int64;
begin
  Identity := ExpandConstant('{app}\') + IdentityName;
  CheckPath(Identity, False);
  if GetIniString('Klicky', 'AppId', '', Identity) <> '{#KlickyAppId}' then
    RaiseException('This folder is not owned by the Klicky installer. Move portable copies elsewhere first.');
  Expected := GetIniString('Klicky', 'CliSHA256', '', Identity);
  if Length(Expected) <> 64 then RaiseException('The installed control identity is invalid.');
  Result := AttributesIfPresent(ExpandConstant('{app}\klicky.exe')) <> InvalidAttributes;
  if Result then begin
    CheckPath(ExpandConstant('{app}\klicky.exe'), False);
    if CompareText(GetSHA256OfFile(ExpandConstant('{app}\klicky.exe')), Expected) <> 0 then
      RaiseException('The installed control executable differs from its installer identity. It was not executed.');
  end;
  if IsUninstaller then Exit;
  OldVersion := GetIniString('Klicky', 'Version', '', Identity);
  if not StrToVersion(OldVersion, OldPacked) or not StrToVersion('{#AppVersion}', NewPacked) then
    RaiseException('The installer version identity is invalid.');
  if ComparePackedVersion(OldPacked, NewPacked) > 0 then
    RaiseException('Downgrading Klicky is not supported. Remove the newer application first; your configuration and custom packs will remain.');
end;

procedure PrepareProcess;
var
  Receipt: String;
begin
  Receipt := RunControl('service prepare-update', True);
  if (Receipt <> 'KLICKY_UPDATE_V1 0 0') and (Receipt <> 'KLICKY_UPDATE_V1 0 1') and
     (Receipt <> 'KLICKY_UPDATE_V1 1 0') and (Receipt <> 'KLICKY_UPDATE_V1 1 1') then
    RaiseException('The installed Klicky version did not return a supported preparation receipt.');
  WasRunning := Receipt[18] = '1';
  WasPaused := Receipt[20] = '1';
end;

#include "recovery.iss"

procedure SnapshotDirectory(const Relative: String; Depth: Integer);
var
  Found: TFindRec;
  Name, Source, Destination, Hash: String;
begin
  if Depth > 12 then RaiseException('Too many nested folders in the installed bundle.');
  Source := AddBackslash(ExpandConstant('{app}')) + Relative;
  CheckPath(RemoveBackslashUnlessRoot(Source), True);
  if FindFirstChecked(AddBackslash(Source) + '*', Found) then try
    repeat
      if (Found.Name <> '.') and (Found.Name <> '..') then begin
        SnapshotEntries := SnapshotEntries + 1;
        if SnapshotEntries > 8192 then RaiseException('The managed bundle exceeds the directory-entry backup limit.');
        Name := AddBackslash(Relative) + Found.Name;
        if Relative = '' then Name := Found.Name;
        if (Found.Attributes and ReparsePoint) <> 0 then
          RaiseException('Reparse points are not permitted in the managed bundle: ' + Name);
        if (Found.Attributes and DirectoryAttribute) <> 0 then
          SnapshotDirectory(Name, Depth + 1)
        else if CompareText(Name, MarkerName) <> 0 then begin
          if (Found.SizeHigh <> 0) or (Found.SizeLow > 268435456) or (BackupFiles.Count >= 4096) then
            RaiseException('The managed bundle exceeds installer backup limits.');
          BackupBytes := BackupBytes + Found.SizeLow;
          if BackupBytes > 536870912 then RaiseException('The managed bundle exceeds the 512 MiB backup limit.');
          Source := AddBackslash(ExpandConstant('{app}')) + Name;
          Destination := AddBackslash(BackupDirectory) + 'payload\' + Name;
          if not ForceDirectories(ExtractFileDir(Destination)) then RaiseException('Cannot create recovery folder.');
          Hash := GetSHA256OfFile(Source);
          if not CopyFile(Source, Destination, True) then RaiseException('Cannot back up ' + Name);
          if CompareText(GetSHA256OfFile(Destination), Hash) <> 0 then RaiseException('Recovery copy failed verification: ' + Name);
          BackupFiles.Add(Name);
          BackupHashes.Add(Hash);
        end;
      end;
    until not FindNextChecked(Found);
  finally
    FindClose(Found);
  end;
end;

function RunRegistry(const Arguments: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\reg.exe'), Arguments, '', SW_HIDE,
    ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure BackupUninstallKey;
var
  Path: String;
begin
  HadUninstallKey := RegKeyExists(HKCU64, UninstallKey);
  if not HadUninstallKey then Exit;
  Path := AddBackslash(BackupDirectory) + 'uninstall.reg';
  if not RunRegistry('export "HKCU\' + UninstallKey + '" "' + Path + '" /y /reg:64') then
    RaiseException('Cannot back up the previous Installed Apps registration.');
  UninstallKeyHash := GetSHA256OfFile(Path);
end;

function RestoreUninstallKey: Boolean;
var
  Path, Verified: String;
begin
  Result := True;
  if not HadUninstallKey then begin
    if RegKeyExists(HKCU64, UninstallKey) then Result := RegDeleteKeyIncludingSubkeys(HKCU64, UninstallKey);
    Exit;
  end;
  Path := AddBackslash(BackupDirectory) + 'uninstall.reg';
  Verified := AddBackslash(BackupDirectory) + 'uninstall-restored.reg';
  CheckPath(Path, False);
  if CompareText(GetSHA256OfFile(Path), UninstallKeyHash) <> 0 then begin
    Result := False;
    Exit;
  end;
  if RegKeyExists(HKCU64, UninstallKey) and not RegDeleteKeyIncludingSubkeys(HKCU64, UninstallKey) then begin
    Result := False;
    Exit;
  end;
  Result := RunRegistry('import "' + Path + '" /reg:64') and
    RunRegistry('export "HKCU\' + UninstallKey + '" "' + Verified + '" /y /reg:64');
  if Result then Result := CompareText(GetSHA256OfFile(Verified), UninstallKeyHash) = 0;
end;

procedure BackupStartShortcut;
var
  Path, Destination: String;
begin
  Path := ExpandConstant('{userprograms}\Klicky.lnk');
  CheckParents(ExtractFileDir(Path));
  HadStartShortcut := AttributesIfPresent(Path) <> InvalidAttributes;
  if not HadStartShortcut then Exit;
  CheckPath(Path, False);
  Destination := AddBackslash(BackupDirectory) + 'start-menu.lnk';
  StartShortcutHash := GetSHA256OfFile(Path);
  if not CopyFile(Path, Destination, True) or
     (CompareText(GetSHA256OfFile(Destination), StartShortcutHash) <> 0) then
    RaiseException('Cannot back up the previous Start menu entry.');
end;

function RestoreStartShortcut: Boolean;
var
  Path, Source: String;
begin
  Path := ExpandConstant('{userprograms}\Klicky.lnk');
  CheckParents(ExtractFileDir(Path));
  Result := AttributesIfPresent(Path) = InvalidAttributes;
  if not HadStartShortcut then Exit;
  if not Result then begin
    CheckPath(Path, False);
    Result := CompareText(GetSHA256OfFile(Path), StartShortcutHash) = 0;
    if Result then Exit;
  end;
  Source := AddBackslash(BackupDirectory) + 'start-menu.lnk';
  CheckPath(Source, False);
  Result := (CompareText(GetSHA256OfFile(Source), StartShortcutHash) = 0) and
    ForceDirectories(ExtractFileDir(Path)) and CopyFile(Source, Path, False);
  if Result then Result := CompareText(GetSHA256OfFile(Path), StartShortcutHash) = 0;
end;

procedure MakeBackup;
var
  Parent: String;
begin
  Parent := ExpandConstant('{localappdata}\KlickyInstaller\recovery');
  CheckParents(Parent);
  if not ForceDirectories(Parent) then RaiseException('Cannot create the recovery parent folder.');
  BackupDirectory := GenerateUniqueName(Parent, '.backup');
  if not CreateDirectoryW(BackupDirectory, 0) then begin
    BackupDirectory := '';
    RaiseException('Cannot create a new persistent recovery copy.');
  end;
  BackupFiles := TStringList.Create;
  BackupHashes := TStringList.Create;
  SnapshotDirectory('', 0);
  BackupFiles.SaveToFile(AddBackslash(BackupDirectory) + 'RECOVERY-FILES.txt');
  BackupHashes.SaveToFile(AddBackslash(BackupDirectory) + 'RECOVERY-SHA256.txt');
  BackupUninstallKey;
  BackupStartShortcut;
  Log('Verified previous bundle recovery copy: ' + BackupDirectory);
end;

function RestoreBackup: Boolean;
var
  I: Integer;
  Source, Destination: String;
begin
  Result := True;
  for I := 0 to BackupFiles.Count - 1 do begin
    Source := AddBackslash(BackupDirectory) + 'payload\' + BackupFiles[I];
    Destination := ExpandConstant('{app}\') + BackupFiles[I];
    try
      CheckParents(ExtractFileDir(Source));
      CheckPath(Source, False);
      CheckParents(ExtractFileDir(Destination));
      if FileExists(Destination) then CheckPath(Destination, False);
      if CompareText(GetSHA256OfFile(Source), BackupHashes[I]) <> 0 then
        Result := False
      else if FileExists(Destination) and
         (CompareText(GetSHA256OfFile(Destination), BackupHashes[I]) = 0) then
        Log('Previous file already verified; preserving ' + BackupFiles[I])
      else if not ForceDirectories(ExtractFileDir(Destination)) or
         not CopyFile(Source, Destination, False) or
         (CompareText(GetSHA256OfFile(Destination), BackupHashes[I]) <> 0) then Result := False;
    except
      Log(GetExceptionMessage);
      Result := False;
    end;
  end;
  try
    if not RestoreUninstallKey then Result := False;
    if not RestoreStartShortcut then Result := False;
  except
    Log(GetExceptionMessage);
    Result := False;
  end;
end;

procedure RestartPrevious;
var
  Arguments: String;
begin
  if not WasRunning then Exit;
  WasRunning := False;
  Arguments := 'service start';
  if WasPaused then Arguments := Arguments + ' --paused';
  try
    CheckIdentity;
    RunControl(Arguments, False);
  except
    PostInstallWarning := True;
    Log(GetExceptionMessage);
    SuppressibleMsgBox('Klicky files are ready, but restarting was not confirmed. Open Klicky from Start when ready.', mbError, MB_OK, IDOK);
  end;
end;

procedure CheckEmptyDestination;
var
  Found: TFindRec;
begin
  if not DirExists(ExpandConstant('{app}')) then Exit;
  if FindFirstChecked(ExpandConstant('{app}\*'), Found) then try
    repeat
      if (Found.Name <> '.') and (Found.Name <> '..') and (Found.Name <> MarkerName) then
        RaiseException('The destination is not an empty installer-owned Klicky folder. Portable copies are preserved.');
    until not FindNextChecked(Found);
  finally
    FindClose(Found);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if Prepared then Exit;
  try
    if BackupDirectory <> '' then RaiseException('A preparation backup already exists. Cancel this installer before retrying; the recovery copy is preserved at ' + BackupDirectory);
    CheckInstallLocation;
    HadInstall := FileExists(ExpandConstant('{app}\') + IdentityName);
    if HadInstall then begin
      OfflineRecovery := not CheckIdentity;
      if not OfflineRecovery then PrepareProcess;
    end else CheckEmptyDestination;
    if not ForceDirectories(ExpandConstant('{app}')) then RaiseException('Cannot create the Klicky application folder.');
    LockBundle;
    if HadInstall <> FileExists(ExpandConstant('{app}\') + IdentityName) then
      RaiseException('Klicky installation ownership changed during preparation. Cancel and retry.');
    if HadInstall then begin
      if OfflineRecovery = CheckIdentity then
        RaiseException('The installed control executable changed during preparation. Cancel and retry.');
      if OfflineRecovery then Log('Repairing an inactive owned bundle without running its missing control executable.');
      MakeBackup;
    end else CheckEmptyDestination;
    Prepared := True;
  except
    Result := GetExceptionMessage;
    UnlockBundle;
    RestartPrevious;
  end;
end;

{ User PATH. Only HKCU\Environment is touched, never the machine PATH. PathEntry under
  PathStateKey records the one entry this installer appended, so uninstall removes that
  entry and nothing else. An entry the user already had is never recorded or removed. }
function NormalizePathEntry(Entry: String; Kind: LongWord): String;
var
  Local: String;
begin
  Result := Trim(Entry);
  if (Length(Result) >= 2) and (Result[1] = '"') and (Result[Length(Result)] = '"') then
    Result := Trim(Copy(Result, 2, Length(Result) - 2));
  Local := '%LOCALAPPDATA%';
  if (Kind = RegExpandSz) and (CompareText(Copy(Result, 1, Length(Local)), Local) = 0) then
    Result := ExpandConstant('{localappdata}') + Copy(Result, Length(Local) + 1, MaxInt);
  while (Length(Result) > 3) and (Result[Length(Result)] = '\') do
    Delete(Result, Length(Result), 1);
end;

function ReadUserPath(var Value: String): Boolean;
begin
  Value := '';
  Result := True;
  if RegValueExists(HKCU, EnvironmentKey, PathValueName) then
    Result := RegQueryStringValue(HKCU, EnvironmentKey, PathValueName, Value);
end;

function PathEntryIndex(const Path, Entry: String; Last, Exact: Boolean; Kind: LongWord): Integer;
var
  Rest, Part, Wanted: String;
  Index, Cut: Integer;
begin
  Result := -1;
  Wanted := NormalizePathEntry(Entry, RegSz);
  if Exact then Wanted := Trim(Entry);
  Rest := Path;
  Index := 0;
  repeat
    Cut := Pos(';', Rest);
    if Cut = 0 then Part := Rest else Part := Copy(Rest, 1, Cut - 1);
    if (Part <> '') and (Exact and (CompareText(Trim(Part), Wanted) = 0) or
       not Exact and (CompareText(NormalizePathEntry(Part, Kind), Wanted) = 0)) then begin
      Result := Index;
      if not Last then Exit;
    end;
    Index := Index + 1;
    if Cut = 0 then Break;
    Rest := Copy(Rest, Cut + 1, MaxInt);
  until False;
end;

{ The registry type of the user PATH: 0 when the value is absent, else REG_SZ (1),
  REG_EXPAND_SZ (2) or another type. Inno has no call for this, so ask the registry. }
function UserPathKind: LongWord;
var
  Key: NativeUInt;
  Code: LongInt;
  Kind: LongWord;
begin
  Result := 0;
  Code := RegOpenKeyExW($80000001, EnvironmentKey, 0, 1, Key);
  if Code = 2 then Exit;
  if Code <> 0 then RaiseException('The user environment could not be opened; the user PATH was left unchanged.');
  try
    Kind := 0;
    Code := RegQueryValueExW(Key, PathValueName, 0, Kind, 0, 0);
    if Code = 2 then Exit;
    if Code <> 0 then RaiseException('The user PATH type could not be read; it was left unchanged.');
    Result := Kind;
  finally
    RegCloseKey(Key);
  end;
end;

{ Write the user PATH keeping the given registry type. The result is only a hint; callers
  read the value back to learn what was stored. }
procedure WriteUserPath(const Value: String; Kind: LongWord);
begin
  if Kind = RegSz then RegWriteStringValue(HKCU, EnvironmentKey, PathValueName, Value)
  else RegWriteExpandStringValue(HKCU, EnvironmentKey, PathValueName, Value);
end;

function UserPathIs(const Value: String; Kind: LongWord): Boolean;
var
  Current: String;
begin
  if UserPathKind <> Kind then begin
    Result := False;
    Exit;
  end;
  if Kind = 0 then Result := not RegValueExists(HKCU, EnvironmentKey, PathValueName)
  else Result := RegQueryStringValue(HKCU, EnvironmentKey, PathValueName, Current) and
    (Current = Value) and (UserPathKind = Kind);
end;

procedure CheckUserPathSnapshot(const Value: String; Kind: LongWord);
begin
  { Inno and the registry have no compare-and-set for a value. Check again as
    late as possible to narrow the window for overwriting a concurrent edit. }
  if not UserPathIs(Value, Kind) then
    RaiseException('The user PATH changed while Setup was preparing an update; this update was skipped.');
end;

procedure ClearPathReceipt;
begin
  RegDeleteValue(HKCU, PathStateKey, PathStateValue);
  RegDeleteValue(HKCU, PathStateKey, PathSeparatorValue);
  RegDeleteValue(HKCU, PathStateKey, PathOriginalValue);
  RegDeleteKeyIfEmpty(HKCU, PathStateKey);
  RegDeleteKeyIfEmpty(HKCU, 'Software\Klicky');
end;

procedure AddUserPath;
var
  Directory, Path, Updated, OriginalState: String;
  Separator: Boolean;
  Kind, WriteKind: LongWord;
begin
  Directory := RemoveBackslashUnlessRoot(ExpandConstant('{app}'));
  Kind := UserPathKind;
  if (Kind <> 0) and (Kind <> RegSz) and (Kind <> RegExpandSz) then
    RaiseException('The user PATH has an unsupported registry type; it was left unchanged.');
  if not ReadUserPath(Path) then RaiseException('The user PATH could not be read; it was left unchanged.');
  if PathEntryIndex(Path, Directory, False, False, Kind) >= 0 then begin
    Log('The Klicky folder is already on the user PATH; leaving it as it is.');
    Exit;
  end;
  Separator := (Path <> '') and (Path[Length(Path)] <> ';');
  Updated := Path;
  if Separator then Updated := Updated + ';';
  Updated := Updated + Directory;
  WriteKind := Kind;
  if Kind = 0 then WriteKind := RegExpandSz;
  OriginalState := 'present';
  if Kind = 0 then OriginalState := 'absent';
  { Record what is about to change first. If any part of the record fails, nothing was
    changed yet, so drop the partial record and stop. }
  if not (RegWriteStringValue(HKCU, PathStateKey, PathStateValue, Directory) and
          RegWriteStringValue(HKCU, PathStateKey, PathSeparatorValue, IntToStr(Ord(Separator))) and
          RegWriteStringValue(HKCU, PathStateKey, PathOriginalValue, OriginalState)) then begin
    ClearPathReceipt;
    RaiseException('The PATH entry could not be recorded; the user PATH was left unchanged.');
  end;
  try
    CheckUserPathSnapshot(Path, Kind);
  except
    { This attempt did not write PATH, so its provisional receipt owns nothing. }
    ClearPathReceipt;
    RaiseException(GetExceptionMessage);
  end;
  WriteUserPath(Updated, WriteKind);
  if UserPathIs(Updated, WriteKind) then begin
    PathAddedNow := True;
    Exit;
  end;
  if UserPathIs(Path, Kind) then begin
    { The write did not happen: the PATH is as it was, so the record must go too. }
    ClearPathReceipt;
    RaiseException('The user PATH could not be updated.');
  end;
  { The PATH changed in a way we cannot confirm. Keep the record so uninstall can still
    find and remove the entry if it is there. }
  RaiseException('The user PATH could not be verified after the update.');
end;

procedure RemoveUserPath;
var
  Added, Separator, OriginalState, Path, Before, After, Updated: String;
  Index, I, Cut: Integer;
  Kind: LongWord;
  Response: NativeUInt;
begin
  if not RegQueryStringValue(HKCU, PathStateKey, PathStateValue, Added) then Exit;
  if not RegQueryStringValue(HKCU, PathStateKey, PathSeparatorValue, Separator) then Separator := '0';
  if not RegQueryStringValue(HKCU, PathStateKey, PathOriginalValue, OriginalState) then OriginalState := 'present';
  Kind := UserPathKind;
  if (Kind <> 0) and (Kind <> RegSz) and (Kind <> RegExpandSz) then
    RaiseException('The user PATH has an unsupported registry type; it was left unchanged.');
  if not ReadUserPath(Path) then RaiseException('The user PATH could not be read; it was left unchanged.');
  Index := PathEntryIndex(Path, Added, True, True, Kind);
  if Index >= 0 then begin
    Before := '';
    After := Path;
    for I := 0 to Index - 1 do begin
      Cut := Pos(';', After);
      Before := Before + Copy(After, 1, Cut);
      After := Copy(After, Cut + 1, MaxInt);
    end;
    { After now starts with the recorded entry. Remove only its text and keep the
      delimiter after it, which belongs to whoever put it there. }
    Cut := Pos(';', After);
    if Cut = 0 then After := '' else After := Copy(After, Cut, MaxInt);
    { The delimiter before the entry is ours only if the installer inserted it. }
    if (Separator = '1') and (Before <> '') then Delete(Before, Length(Before), 1);
    Updated := Before + After;
    { Keep the receipt if cleanup cannot safely proceed. }
    CheckUserPathSnapshot(Path, Kind);
    if (Updated = '') and (OriginalState = 'absent') then
      RegDeleteValue(HKCU, EnvironmentKey, PathValueName)
    else
      WriteUserPath(Updated, Kind);
    if (Updated = '') and (OriginalState = 'absent') then begin
      if RegValueExists(HKCU, EnvironmentKey, PathValueName) then RaiseException('The user PATH could not be updated.');
    end else if not UserPathIs(Updated, Kind) then
      RaiseException('The user PATH could not be updated.');
    { Inno broadcasts before usPostUninstall. Notify launchers after our later
      mutation as well; a hung receiver must not block uninstall indefinitely. }
    SendMessageTimeoutW($FFFF, $001A, 0, 'Environment', $0002, 1000, Response);
  end;
  ClearPathReceipt;
end;

function OfferLaunch: Boolean;
begin
  Result := not HadInstall;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then begin
    Committed := True;
    UnlockBundle;
    if not HadInstall and WizardIsTaskSelected('startup') then try
      if RunControl('service register-startup', True) <> 'KLICKY_STARTUP_V1 REGISTERED' then
        RaiseException('Unexpected login registration response.');
    except
      PostInstallWarning := True;
      Log(GetExceptionMessage);
      SuppressibleMsgBox('Klicky was installed, but login startup could not be registered. Use its tray menu to inspect the conflict. Existing startup entries were preserved.', mbError, MB_OK, IDOK);
    end;
    try
      AddUserPath;
    except
      PostInstallWarning := True;
      Log(GetExceptionMessage);
      SuppressibleMsgBox('Klicky was installed, but its folder could not be added to your PATH. Run klicky.exe by its full path, or add the folder yourself.', mbError, MB_OK, IDOK);
    end;
    RestartPrevious;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
var
  Delta: Integer;
begin
  if (CurPageID = wpFinished) and PathAddedNow then begin
    WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + #13#10#13#10 +
      'The klicky command was added to your user PATH. If a new terminal cannot find it, sign out of Windows and back in.';
    { The label is already sized; grow it and move the launch checkbox down. }
    Delta := WizardForm.AdjustLabelHeight(WizardForm.FinishedLabel);
    WizardForm.RunList.Top := WizardForm.RunList.Top + Delta;
    WizardForm.RunList.Height := WizardForm.RunList.Height - Delta;
  end;
end;

procedure DeinitializeSetup;
var
  Restored: Boolean;
begin
  Restored := True;
  if Prepared and not Committed and HadInstall then Restored := RestoreBackup;
  UnlockBundle;
  if Prepared and not Committed and not HadInstall then begin
    DeleteFile(ExpandConstant('{app}\') + MarkerName);
    RemoveDir(ExpandConstant('{app}'));
  end;
  if Prepared and not Committed and Restored then RestartPrevious;
  if BackupDirectory <> '' then begin
    if Committed or (Prepared and Restored) then begin
      CheckParents(BackupDirectory);
      if not DelTree(BackupDirectory, True, True, True) then Log('Recovery copy cleanup incomplete: ' + BackupDirectory);
    end
    else
      SuppressibleMsgBox('The recovery copy was preserved at ' + BackupDirectory + '. Do not run a partial bundle; restore these files before retrying.', mbError, MB_OK, IDOK);
  end;
  if BackupFiles <> nil then BackupFiles.Free;
  if BackupHashes <> nil then BackupHashes.Free;
end;

function GetCustomSetupExitCode: Integer;
begin
  Result := 0;
  if PostInstallWarning then Result := 10;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Receipt: String;
begin
  if Step = usAppMutexCheck then begin
    { Inno 7.1.1 calls this after confirmation and before any removal. Exceptions are fatal. }
    CheckInstallLocation;
    OfflineRecovery := not CheckIdentity;
    if not OfflineRecovery then PrepareProcess;
    LockBundle;
    if OfflineRecovery = CheckIdentity then
      RaiseException('The installed control executable changed during preparation. Cancel and retry.');
  end else if Step = usUninstall then begin
    if OfflineRecovery then RemoveOfflineStartup
    else begin
      Receipt := RunControl('service unregister-startup', True);
      if (Receipt <> 'KLICKY_STARTUP_V1 ABSENT') and (Receipt <> 'KLICKY_STARTUP_V1 FOREIGN') then
        RaiseException('Login shortcut removal was not confirmed. No bundle files were removed.');
    end;
    RemovalStarted := True;
  end else if Step = usPostUninstall then begin
    try
      RemoveUserPath;
    except
      Log(GetExceptionMessage);
      SuppressibleMsgBox('Klicky was removed, but its entry could not be taken off your PATH. Remove the Klicky folder from your user PATH in Environment Variables.', mbError, MB_OK, IDOK);
    end;
    UnlockBundle;
    DeleteFile(ExpandConstant('{app}\') + MarkerName);
    RemoveDir(ExpandConstant('{app}'));
  end;
end;

procedure DeinitializeUninstall;
begin
  UnlockBundle;
  if not RemovalStarted then RestartPrevious;
end;
