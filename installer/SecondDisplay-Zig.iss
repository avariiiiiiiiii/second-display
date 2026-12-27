; SecondDisplay Zig Host installer (Inno Setup 6).
; Built with scripts\build-installers.ps1.

#define MyAppName "SecondDisplay (Zig)"
#define MyAppPublisher "SecondDisplay"
#define HostExeName "SecondDisplay.Host.Zig.exe"
#define TaskName "SecondDisplayHostZig"

#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif

#ifndef SourceDir
  #define SourceDir "..\build\staging-zig"
#endif

; Pass /DLangRu or /DLangEn for single-language installers; neither = multi-language.
#ifdef LangRu
  #define OutName "SecondDisplay-Zig-Setup-" + MyAppVersion + "-ru"
#else
  #ifdef LangEn
    #define OutName "SecondDisplay-Zig-Setup-" + MyAppVersion + "-en"
  #else
    #define OutName "SecondDisplay-Zig-Setup-" + MyAppVersion
  #endif
#endif

[Setup]
AppId={{3E7A5C1D-6B42-4D8F-9A10-2C4E8F6B7D93}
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
OutputBaseFilename={#OutName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName={#MyAppName} {#MyAppVersion}
CloseApplications=no
ShowLanguageDialog=yes

[Languages]
#ifdef LangRu
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
#else
  #ifdef LangEn
Name: "en"; MessagesFile: "compiler:Default.isl"
  #else
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
  #endif
#endif

[CustomMessages]
#ifdef LangRu
AutostartTask=Запускать SecondDisplay (Zig) при входе в систему (нужны права администратора)
AutostartGroup=Автозапуск:
RunNow=Запустить SecondDisplay (Zig) сейчас
UninstallProgram=Удалить {#MyAppName}
#else
  #ifdef LangEn
AutostartTask=Start SecondDisplay (Zig) automatically at logon (requires administrator privileges)
AutostartGroup=Autostart:
RunNow=Start SecondDisplay (Zig) now
UninstallProgram=Uninstall {#MyAppName}
  #else
en.AutostartTask=Start SecondDisplay (Zig) automatically at logon (requires administrator privileges)
en.AutostartGroup=Autostart:
en.RunNow=Start SecondDisplay (Zig) now
en.UninstallProgram=Uninstall {#MyAppName}
ru.AutostartTask=Запускать SecondDisplay (Zig) при входе в систему (нужны права администратора)
ru.AutostartGroup=Автозапуск:
ru.RunNow=Запустить SecondDisplay (Zig) сейчас
ru.UninstallProgram=Удалить {#MyAppName}
  #endif
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:AutostartGroup}"; Flags: checkedonce

[Files]
; Host executable and aliases
Source: "{#SourceDir}\host\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
; Bundled platform-tools (adb + dlls)
Source: "{#SourceDir}\platform-tools\*"; DestDir: "{app}\platform-tools"; Flags: ignoreversion
; Android client APK
Source: "{#SourceDir}\android\*"; DestDir: "{app}"; Flags: ignoreversion
; Setup helper script
Source: "{#SourceDir}\seconddisplay-setup.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#HostExeName}"; WorkingDir: "{app}"
Name: "{group}\{cm:UninstallProgram}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#HostExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#HostExeName}"; Description: "{cm:RunNow}"; Flags: postinstall nowait skipifsilent

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\seconddisplay-setup.ps1"" -AppDir ""{app}"" -ExeName ""{#HostExeName}"" -TaskName ""{#TaskName}"" -UnregisterTask -PurgeLogs"; Flags: runhidden waituntilterminated; RunOnceId: "UnregTask"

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
    // Terminate any running host instance before copying new files
    Exec('powershell.exe', '-NoProfile -Command "Stop-Process -Name ''SecondDisplay.Host*'' -Force -ErrorAction SilentlyContinue"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;

  if CurStep = ssPostInstall then
  begin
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
        MsgBox('Не удалось зарегистрировать автозапуск (нужны права администратора).', mbError, MB_OK);
    end
    else
      MsgBox('Не удалось выполнить пост-установку (seconddisplay-setup.ps1).', mbError, MB_OK);
  end;
end;
