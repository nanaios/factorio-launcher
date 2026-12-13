; Windows 版のインストーラーの定義（Inno Setup 6.6 以降）。決めごとの理由は docs/DESIGN.md の 11 章にある。
;
;   cargo build --release
;   & "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\factorio-launcher.iss
;
; target\dist\ に factorio-launcher-v<バージョン>-windows-x64-setup.exe ができる。

#define AppName "Factorio Launcher"
#define ExeName "factorio-launcher.exe"
#define ExePath AddBackslash(SourcePath) + "..\target\release\" + ExeName
#define Repository "https://github.com/nanaios/factorio-launcher"

; バージョンは、実行ファイルに埋め込まれているもの（app/build.rs が Cargo.toml から入れる）を使う
#define AppVersion GetFileProductVersion(ExePath)
#if AppVersion == ""
  #error 実行ファイルがないか、バージョンが埋め込まれていません。先に cargo build --release を実行してください
#endif

[Setup]
; 入っているものの更新だと見分けるための ID。変えると、別のアプリとしてもう 1 つ入ってしまう
AppId={{469366DE-2ECB-42B1-BD2B-A63709C17DAB}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=nanaios
AppPublisherURL={#Repository}
AppSupportURL={#Repository}/issues
AppUpdatesURL={#Repository}/releases
VersionInfoVersion={#GetVersionNumbersString(ExePath)}
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#ExeName}

; プロファイルなどのデータはユーザーごとに持つので、アプリも自分のユーザーにだけ入れる。管理者の権限もいらない
PrivilegesRequired=lowest
; ここでは %LOCALAPPDATA%\Programs になる
DefaultDirName={autopf}\{#AppName}
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

; 動いているランチャーは更新の前に閉じる。開き直すのは、最後の画面のチェックに任せる
CloseApplications=yes
RestartApplications=no

; 絵は cargo run -p factorio-launcher --example make_icon で作る。DynamicDark は、Windows が暗いテーマのときに使われる
WizardStyle=modern dynamic
SetupIconFile=..\crates\app\assets\icon.ico
WizardImageFile=wizard.png
WizardImageFileDynamicDark=wizard.png
WizardImageBackColor=#1f1e1f
WizardImageBackColorDynamicDark=#1f1e1f
WizardSmallImageFile=wizard-small.png
WizardSmallImageFileDynamicDark=wizard-small.png
DisableProgramGroupPage=yes
DisableReadyPage=yes

OutputDir=..\target\dist
OutputBaseFilename=factorio-launcher-v{#AppVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"

[Messages]
SelectTasksLabel2=必要なものを選んで、「インストール」をクリックしてください。
ConfirmUninstall=%1 をアンインストールしますか？%n%nプロファイル（Mod とセーブ）は、消さずに残します。

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
; 実行ファイルに埋め込んだ Titillium Web のライセンス（OFL は同梱が条件）
Source: "..\crates\app\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "LICENSE-TitilliumWeb.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#ExeName}"
; 更新では触らない。利用者が消したアイコンが、更新のたびに戻ってしまうため
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#ExeName}"; Tasks: desktopicon; Check: not IsUpdate

[Run]
Filename: "{app}\{#ExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
// すでに入っているものの更新か。
function IsUpdate: Boolean;
begin
  Result := WizardForm.PrevAppDir <> '';
end;

// 更新では何も選ばせず、「準備完了」だけを出す（DisableReadyPage は、先にほかの画面を出していなければ効かない）。
function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = wpSelectTasks) and IsUpdate;
end;

// その「準備完了」には、選んだものの一覧を出さない。
function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo,
  MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := '';
end;

// 初めて入れるときは「準備完了」を省くので、その前の画面のボタンを「インストール」にする。
procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID in [wpSelectTasks, wpReady] then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall)
  else if CurPageID = wpFinished then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonFinish)
  else
    WizardForm.NextButton.Caption := SetupMessage(msgButtonNext);
end;

// 動いている実行ファイルは、書き込み用には開けない。
function IsLauncherRunning: Boolean;
var
  ExePath: String;
begin
  Result := False;
  ExePath := ExpandConstant('{app}\{#ExeName}');
  if FileExists(ExePath) then
    try
      TFileStream.Create(ExePath, fmOpenReadWrite).Free;
    except
      Result := True;
    end;
end;

// 更新のときと違い、アンインストールでは Inno Setup がアプリを閉じてくれない。動いたまま進めると
// 実行ファイルが残るので、閉じてもらう。
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Message: String;
begin
  if CurUninstallStep <> usAppMutexCheck then
    Exit;
  Message := FmtMessage(SetupMessage(msgUninstallAppRunningError), ['{#AppName}']);
  while IsLauncherRunning do
    if SuppressibleMsgBox(Message, mbError, MB_OKCANCEL, IDCANCEL) <> IDOK then
      Abort;
end;
