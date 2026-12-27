; SecondDisplay Native Rust installer (Inno Setup 6).
; Installs the dependency-free Rust host and switches logon startup from HolyC.

#define MyAppName "SecondDisplay (Native Rust)"
#define MyAppPublisher "SecondDisplay"
#define HostExeName "SecondDisplay.Host.Native.exe"
#define TaskName "SecondDisplayHostNative"
#define LegacyTaskName "SecondDisplayHostHolyC"
#define LegacyExeName "SecondDisplay.Host.HolyC.exe"

#ifndef MyAppVersion
  #define MyAppVersion "0.1.1"
#endif

#ifndef SourceDir
  #define SourceDir "..\build\staging-native-rust"
#endif

[Setup]
AppId={{C795AD7C-5179-46E1-9C71-9A9F36DD184C}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\releases
OutputBaseFilename=SecondDisplay-Native-Rust-Setup-{#MyAppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName={#MyAppName} {#MyAppVersion}
CloseApplications=no
ShowLanguageDialog=yes

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ru.UninstallProgram=Удалить {#MyAppName}
en.UninstallProgram=Uninstall {#MyAppName}
ru.AutostartTask=Запускать SecondDisplay (Native Rust) при входе в систему (нужны права администратора)
ru.AutostartGroup=Автозапуск:
ru.RunNow=Запустить SecondDisplay (Native Rust) сейчас
en.AutostartTask=Start SecondDisplay (Native Rust) automatically at logon (requires administrator privileges)
en.AutostartGroup=Autostart:
en.RunNow=Start SecondDisplay (Native Rust) now

[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"; GroupDescription: "Дополнительно:"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:AutostartGroup}"; Flags: checkedonce

[Run]
Filename: "{app}\{#HostExeName}"; Parameters: "--auto"; Description: "{cm:RunNow}"; Flags: postinstall nowait skipifsilent

[Files]
Source: "{#SourceDir}\host\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#SourceDir}\platform-tools\*"; DestDir: "{app}\platform-tools"; Flags: ignoreversion
Source: "{#SourceDir}\android\*"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\seconddisplay-setup.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#HostExeName}"; WorkingDir: "{app}"
Name: "{group}\{cm:UninstallProgram}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#HostExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\seconddisplay-setup.ps1"" -AppDir ""{app}"" -ExeName ""{#HostExeName}"" -TaskName ""{#TaskName}"" -UnregisterTask -PurgeLogs"; Flags: runhidden waituntilterminated; RunOnceId: "UnregNativeTask"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\platform-tools"

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  Params: String;
  ResultCode: Integer;
begin
  if CurStep = ssInstall then
  begin
    // Stop the active host before installing the new executable.
    Exec('powershell.exe', '-NoProfile -Command "Stop-Process -Name ''SecondDisplay.Host*'' -Force -ErrorAction SilentlyContinue"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;

  if CurStep = ssPostInstall then
  begin
    // Remove the old HolyC logon task first, so the next logon starts Native Rust only.
    Params := '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant('{app}\seconddisplay-setup.ps1') +
              '" -AppDir "' + ExpandConstant('{app}') + '" -ExeName "{#LegacyExeName}" -TaskName "{#LegacyTaskName}" -UnregisterTask';
    if not Exec('powershell.exe', Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    begin
      MsgBox('Не удалось отключить автозапуск предыдущего хоста. Проверьте задачу SecondDisplayHostHolyC.', mbError, MB_OK);
      exit;
    end;

    // Register Native Rust at logon (unless the user unchecked it) and push the bundled Android client APK (with ADB Guard).
    Params := '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant('{app}\seconddisplay-setup.ps1') +
              '" -AppDir "' + ExpandConstant('{app}') + '" -ExeName "{#HostExeName}" -TaskName "{#TaskName}"';
    if WizardIsTaskSelected('autostart') then
      Params := Params + ' -RegisterTask';
    Params := Params + ' -PushApk';
    if Exec('powershell.exe', Params, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    begin
      if ResultCode = 2 then
        MsgBox('Хост установлен, но приложение НЕ удалось поставить на планшет.' + #13#10 + #13#10 +
               'Подключите планшет по USB, включите «Отладку по USB» и подтвердите запрос на планшете, ' +
               'затем повторите установку клиента командой:' + #13#10 +
               '"' + ExpandConstant('{app}\seconddisplay-setup.ps1') + '" -AppDir "' + ExpandConstant('{app}') + '" -PushApk',
               mbInformation, MB_OK);
      if ResultCode = 1 then
        MsgBox('Native Rust установлен, но не удалось зарегистрировать автозапуск. Запустите установщик от имени администратора повторно.', mbError, MB_OK);
    end
    else
      MsgBox('Не удалось выполнить пост-установку (seconddisplay-setup.ps1).', mbError, MB_OK);
  end;
end;
