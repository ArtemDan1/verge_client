; Инсталлятор Verge для Windows — аналог .pkg на macOS.
;
; Версия приходит снаружи: iscc /DAppVersion=1.2.3. Единственный источник —
; поле version в pubspec.yaml, см. scripts/make_installer.ps1.
#ifndef AppVersion
  #error AppVersion не задан: собирайте через scripts/make_installer.ps1
#endif

; С /DTauri собирается Tauri-версия: тот же AppId, поэтому она ставится поверх
; Flutter-версии. TargetDir — каталог release от cargo.
#define AppName "Verge"
#ifdef Tauri
  #define AppExeName "Verge.exe"
  #define Engines SourcePath + "\..\..\windows\runner\resources"
#else
  #define AppExeName "singbox_flutter.exe"
#endif
#define AppPublisher "Verge"

[Setup]
AppId={{8F3C1D4E-6B2A-4F19-9E77-5C0A1B2D3E4F}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Ставим для всех пользователей: TUN-служба этапа 3 иначе не встанет.
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#SourcePath}\..\..\dist
OutputBaseFilename=Verge-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Обновление поверх запущенной копии: приложение само себя закрывает перед
; запуском инсталлятора (installUpdate в tunnel_channel.cpp), но подстрахуемся.
CloseApplications=yes
RestartApplications=no
; После установки просим Проводник перечитать значки: путь к exe при
; обновлении тот же, и без этого ярлык показывает старую иконку из кэша.
; Заодно подхватывается свежезарегистрированная схема verge://.
ChangesAssociations=yes

[Languages]
; Первый язык — запасной, если язык системы не в списке.
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
english.DownloadTitle=Downloading components
english.DownloadDescription=Downloading Microsoft Visual C++ Redistributable, which Verge needs to run.
english.DownloadFailed=Failed to download Microsoft Visual C++ Redistributable:
english.DownloadContinue=Continue the installation without it? If it is not on this computer, Verge will not start — then install it manually:
english.DownloadRetryHint=Click "No" to try again.
english.InstallingVCRedist=Installing Microsoft Visual C++ Redistributable...
english.WebView2Failed=Failed to download Microsoft Edge WebView2 Runtime, which Verge needs to open its window. Install it manually from microsoft.com.
english.InstallingWebView2=Installing Microsoft Edge WebView2 Runtime...
english.DesktopIcon=Create a desktop shortcut
english.AdditionalTasks=Additional:
english.ServiceDescription=Privileged part of Verge: brings up the TUN tunnel
english.LaunchApp=Launch %1
russian.DownloadTitle=Загрузка компонентов
russian.DownloadDescription=Скачивается Microsoft Visual C++ Redistributable, он нужен для работы Verge.
russian.DownloadFailed=Не удалось скачать Microsoft Visual C++ Redistributable:
russian.DownloadContinue=Продолжить установку без него? Если на компьютере его нет, Verge не запустится — тогда установите его вручную:
russian.DownloadRetryHint=Нажмите «Нет», чтобы попробовать ещё раз.
russian.InstallingVCRedist=Установка Microsoft Visual C++ Redistributable...
russian.WebView2Failed=Не удалось скачать Microsoft Edge WebView2 Runtime, без него окно Verge не откроется. Установите его вручную с сайта microsoft.com.
russian.InstallingWebView2=Установка Microsoft Edge WebView2 Runtime...
russian.DesktopIcon=Создать ярлык на рабочем столе
russian.AdditionalTasks=Дополнительно:
russian.ServiceDescription=Привилегированная часть Verge: поднимает TUN-туннель
russian.LaunchApp=Запустить %1

[Code]
// Microsoft Visual C++ Redistributable 2015–2022 (x64). Без него приложение и
// служба не стартуют на чистой Windows: нет vcruntime140.dll / msvcp140.dll.
// Ставим только если рантайма нет или он старый; сам редистрибутив в
// инсталлятор не кладём (+25 МБ), а скачиваем с постоянного адреса Microsoft.
const
  VCRedistUrl = 'https://aka.ms/vs/17/release/vc_redist.x64.exe';
  VCRedistFile = 'vc_redist.x64.exe';
  // Сборка идёт MSVC из VS 2022 17.10+, а такие бинарники падают на рантайме
  // старше 14.40 (изменился std::mutex) — старый рантайм тоже обновляем.
  VCRedistMinMinor = 40;

var
  DownloadPage: TDownloadWizardPage;
  VCRedistRestart: Boolean;
  // Загрузку уже пробовали со страницей прогресса — второй раз не качаем.
  VCRedistDownloadTried: Boolean;

function VCRedistInView(RootKey: Integer): Boolean;
var
  Key: String;
  Installed, Major, Minor: Cardinal;
begin
  Key := 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64';
  Result := RegQueryDWordValue(RootKey, Key, 'Installed', Installed) and
            (Installed = 1) and
            RegQueryDWordValue(RootKey, Key, 'Major', Major) and
            RegQueryDWordValue(RootKey, Key, 'Minor', Minor) and
            ((Major > 14) or ((Major = 14) and (Minor >= VCRedistMinMinor)));
end;

// Редистрибутив — 32-битный bootstrapper и пишет ключ в WOW6432Node, но
// смотрим оба представления реестра, чтобы не зависеть от этого.
function VCRedistInstalled: Boolean;
begin
  Result := VCRedistInView(HKLM32) or VCRedistInView(HKLM64);
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage(
    CustomMessage('DownloadTitle'),
    CustomMessage('DownloadDescription'),
    nil);
end;

// В интерактивной установке качаем на шаге «Готово к установке» со страницей
// прогресса. Если сети нет — даём повторить или продолжить без рантайма.
function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (CurPageID <> wpReady) or VCRedistInstalled then Exit;
  VCRedistDownloadTried := True;
  DownloadPage.Clear;
  DownloadPage.Add(VCRedistUrl, VCRedistFile, '');
  DownloadPage.Show;
  try
    try
      DownloadPage.Download;
    except
      Log('VC++ Redistributable: загрузка не удалась: ' + GetExceptionMessage);
      if not DownloadPage.AbortedByUser then
        Result := SuppressibleMsgBox(
          CustomMessage('DownloadFailed') + #13#10 +
          GetExceptionMessage + #13#10#13#10 +
          CustomMessage('DownloadContinue') + #13#10 +
          VCRedistUrl + #13#10#13#10 +
          CustomMessage('DownloadRetryHint'),
          mbError, MB_YESNO, IDYES) = IDYES
      else
        Result := False;
    end;
  finally
    DownloadPage.Hide;
  end;
end;

procedure InstallVCRedist;
var
  Path: String;
  ResultCode: Integer;
begin
  if VCRedistInstalled then Exit;
  Path := ExpandConstant('{tmp}\' + VCRedistFile);
  // Запасной путь, если страница загрузки не отработала (например, её
  // пропустили) — качаем здесь же без UI.
  if not FileExists(Path) then
  begin
    if VCRedistDownloadTried then Exit;
    try
      DownloadTemporaryFile(VCRedistUrl, VCRedistFile, '', nil);
    except
      Log('VC++ Redistributable: загрузка не удалась: ' + GetExceptionMessage);
      Exit;
    end;
  end;
  WizardForm.StatusLabel.Caption :=
    CustomMessage('InstallingVCRedist');
  if not Exec(Path, '/install /quiet /norestart', '', SW_HIDE,
              ewWaitUntilTerminated, ResultCode) then
  begin
    Log('VC++ Redistributable: не удалось запустить: ' +
        SysErrorMessage(ResultCode));
    Exit;
  end;
  // 1638 — уже стоит более новая версия, 3010 — нужна перезагрузка.
  if ResultCode = 3010 then
    VCRedistRestart := True
  else if (ResultCode <> 0) and (ResultCode <> 1638) then
    Log('VC++ Redistributable: код завершения ' + IntToStr(ResultCode));
end;

// Служба держит свой exe открытым: без остановки установка новой версии
// поверх старой падает на «файл занят другим процессом».
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Result := '';
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop VergeTunnel', '',
       SW_HIDE, ewWaitUntilTerminated, ResultCode);
  // Дать службе догаснуть: sc.exe возвращается сразу, не дожидаясь остановки.
  Sleep(2000);
end;

#ifdef Tauri
// WebView2 Runtime есть в Windows 11 и свежей Windows 10; где нет — без него
// окно приложения не откроется.
function WebView2Installed: Boolean;
var
  Key, Version: String;
begin
  Key := 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result := (RegQueryStringValue(HKLM32, Key, 'pv', Version) or
             RegQueryStringValue(HKCU, Key, 'pv', Version)) and
            (Version <> '') and (Version <> '0.0.0.0');
end;

procedure InstallWebView2;
var
  ResultCode: Integer;
begin
  if WebView2Installed then Exit;
  try
    DownloadTemporaryFile('https://go.microsoft.com/fwlink/p/?LinkId=2124703',
                          'MicrosoftEdgeWebview2Setup.exe', '', nil);
  except
    Log('WebView2: загрузка не удалась: ' + GetExceptionMessage);
    SuppressibleMsgBox(CustomMessage('WebView2Failed'), mbError, MB_OK, IDOK);
    Exit;
  end;
  WizardForm.StatusLabel.Caption := CustomMessage('InstallingWebView2');
  if not Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), '/silent /install', '',
              SW_HIDE, ewWaitUntilTerminated, ResultCode) or (ResultCode <> 0) then
    Log('WebView2: код завершения ' + IntToStr(ResultCode));
end;
#endif

// Рантайм ставим до копирования файлов: к [Run] со стартом службы и запуском
// приложения он уже должен быть на месте.
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
  begin
    InstallVCRedist;
#ifdef Tauri
    InstallWebView2;
#endif
  end;
end;

function NeedRestart: Boolean;
begin
  Result := VCRedistRestart;
end;

[Files]
#ifdef Tauri
Source: "{#TargetDir}\Verge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#TargetDir}\verge_service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Engines}\sing-box.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Engines}\xray.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Engines}\libcronet.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Engines}\wintun.dll"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; Остатки Flutter-версии в том же каталоге.
Type: files; Name: "{app}\singbox_flutter.exe"
Type: files; Name: "{app}\flutter_windows.dll"
Type: files; Name: "{app}\*_plugin.dll"
Type: files; Name: "{app}\dartjni.dll"
Type: filesandordirs; Name: "{app}\data"
#else
Source: "{#SourcePath}\..\..\build\windows\x64\runner\Release\*"; \
  DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; \
  Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; \
  GroupDescription: "{cm:AdditionalTasks}"

[Registry]
; Схема verge:// — импорт подписки одним кликом из браузера. На macOS её
; объявляет Info.plist, здесь регистрируем руками.
Root: HKLM; Subkey: "Software\Classes\verge"; ValueType: string; \
  ValueName: ""; ValueData: "URL:Verge Protocol"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\verge"; ValueType: string; \
  ValueName: "URL Protocol"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\verge\DefaultIcon"; ValueType: string; \
  ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKLM; Subkey: "Software\Classes\verge\shell\open\command"; \
  ValueType: string; ValueName: ""; \
  ValueData: """{app}\{#AppExeName}"" ""%1"""

[Run]
; Служба создаётся с автозапуском: приложение стартует без прав администратора
; и поднять её само не сможет.
Filename: "{sys}\sc.exe"; \
  Parameters: "create VergeTunnel binPath= ""{app}\verge_service.exe"" start= auto DisplayName= ""Verge Tunnel"""; \
  Flags: runhidden
Filename: "{sys}\sc.exe"; \
  Parameters: "description VergeTunnel ""{cm:ServiceDescription}"""; \
  Flags: runhidden
; Автоперезапуск при сбое: без службы TUN-режим недоступен целиком, и
; единичное падение не должно требовать переустановки. Счётчик сбоев
; сбрасывается раз в сутки.
Filename: "{sys}\sc.exe"; \
  Parameters: "failure VergeTunnel reset= 86400 actions= restart/5000/restart/5000/restart/5000"; \
  Flags: runhidden
Filename: "{sys}\sc.exe"; Parameters: "start VergeTunnel"; Flags: runhidden

Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchApp,{#AppName}}"; \
  Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\sc.exe"; Parameters: "stop VergeTunnel"; Flags: runhidden; \
  RunOnceId: "StopService"
Filename: "{sys}\sc.exe"; Parameters: "delete VergeTunnel"; Flags: runhidden; \
  RunOnceId: "DeleteService"

[UninstallDelete]
; Подчищаем каталог целиком: sing-box пишет рядом с собой временные файлы,
; которых инсталлятор не ставил и сам бы не удалил.
;
; Настройки, подписки и geo-ассеты живут не здесь, а в %APPDATA% (main.dart
; берёт getApplicationSupportDirectory) и удаление их НЕ трогает — переустановка
; сохраняет состояние пользователя.
Type: filesandordirs; Name: "{app}"
