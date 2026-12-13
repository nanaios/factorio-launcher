//! プロファイルでの Factorio の起動と、終了の検知。
//!
//! プロファイルのフォルダを write-data にした `config.ini` を作り、`--config` で渡す（DESIGN.md の方式 A）。
//! 標準プロファイルだけは `--config` を渡さず、ランチャーを使わないときと同じように起動する。

use std::{
    fs::{self, File},
    io::{self, Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use jiff::Timestamp;

use crate::{
    DataDir, Error, FactorioInstall, MainData, Profile, Result, Server, error::IoResultExt,
    factorio::STEAM_APP_ID, fs_util, ini::Ini, server, shared,
};

/// Factorio が動いている間、write-data に作って掴んだままにするファイル。
const LOCK_FILE: &str = ".lock";

/// Factorio がゲーム内の操作（Mod の変更など）で自分を再起動することがある。
/// プロセスが終わってからこの間に新しいプロセスが動き出したら、続けて遊んでいるとみなす。
const RESTART_GRACE: Duration = Duration::from_secs(4);
const LOCK_POLL: Duration = Duration::from_millis(500);

/// 起動して何をするか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchTarget {
    /// メインメニューから始める
    MainMenu,
    /// セーブを読み込んで始める
    Save(PathBuf),
    /// 外部サーバーにつないで始める
    Server(Server),
}

/// 起動に必要なもの。
#[derive(Clone, Copy, Debug)]
pub struct LaunchContext<'a> {
    pub install: &'a FactorioInstall,
    pub data_dir: &'a DataDir,
    /// 既存の Factorio のデータ。初めて起動するときに設定やログイン情報を引き継ぐ。
    pub main: Option<&'a MainData>,
}

/// 動いている Factorio。
#[derive(Debug)]
pub struct GameProcess {
    child: Option<Child>,
    profile_dir: PathBuf,
    started: Instant,
}

/// Factorio が終わったときの情報。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameExit {
    /// 終了コード。分からないときは `None`。
    pub code: Option<i32>,
    pub elapsed: Duration,
}

impl GameExit {
    pub fn is_success(&self) -> bool {
        self.code.is_none_or(|code| code == 0)
    }
}

/// プロファイルで Factorio を起動する。`last_played_at` も更新する。
pub fn launch(
    ctx: LaunchContext<'_>,
    profile: &mut Profile,
    target: &LaunchTarget,
) -> Result<GameProcess> {
    if is_locked(&profile.dir) || ctx.main.is_some_and(MainData::is_running) {
        return Err(Error::AlreadyRunning);
    }
    if let LaunchTarget::Save(path) = target
        && !path.is_file()
    {
        return Err(Error::SaveNotFound(path.clone()));
    }

    if !profile.is_standard() {
        let share_blueprints = profile.meta.share_blueprints;
        let shared_dir = ctx.data_dir.shared_dir();
        // 前回の終了を見届けられなかったとき（ランチャーを先に閉じたなど）のぶんを集めてから配る
        shared::collect(&profile.dir, &shared_dir, share_blueprints)?;
        shared::distribute(
            &profile.dir,
            &shared_dir,
            ctx.main.map(MainData::dir),
            share_blueprints,
        )?;
    }
    let config = if needs_config(ctx, profile) {
        Some(prepare_config(ctx, profile)?)
    } else {
        None
    };

    let child = command(ctx.install, config.as_deref(), target)?
        .spawn()
        .at(&ctx.install.exe)?;
    let process = GameProcess {
        child: Some(child),
        profile_dir: profile.dir.clone(),
        started: Instant::now(),
    };
    let now = Timestamp::now();
    profile.meta.last_played_at = Some(now);
    if let LaunchTarget::Server(server) = target
        && let Some(server) = server::find_mut(profile, &server.address)
    {
        server.last_played_at = Some(now);
    }
    profile.save_meta()?;
    Ok(process)
}

/// `--config` で設定ファイルを渡すか。
///
/// 標準プロファイルでは渡さず、いつもの場所の設定とデータをそのまま使わせる。
/// ただし環境変数で場所を変えているときは、渡さないと本物のデータを使ってしまう。
fn needs_config(ctx: LaunchContext<'_>, profile: &Profile) -> bool {
    !profile.is_standard() || ctx.main.is_some_and(MainData::is_overridden)
}

/// 起動する前の Factorio のコマンド。
fn command(
    install: &FactorioInstall,
    config: Option<&Path>,
    target: &LaunchTarget,
) -> Result<Command> {
    let mut command = Command::new(&install.exe);
    if let Some(config) = config {
        command.arg("--config").arg(config);
    }
    match target {
        LaunchTarget::MainMenu => {}
        LaunchTarget::Save(path) => {
            command.arg("--load-game").arg(absolute(path)?);
        }
        LaunchTarget::Server(server) => {
            command.arg("--mp-connect").arg(&server.address);
            if !server.password.is_empty() {
                command.arg("--password").arg(&server.password);
            }
        }
    }
    if install.is_steam_build() {
        // Steam 版は直接起動すると自分を終わらせ、Steam に起動を頼み直す。そのとき引数の確認画面が出て、
        // こちらからは終了も追えなくなる。App ID を環境変数で渡すと頼み直さずにそのまま起動する
        command.env("SteamAppId", STEAM_APP_ID);
    }
    if let Some(dir) = install.exe.parent() {
        command.current_dir(dir);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

/// プロファイル用の `config.ini` を作る。戻り値はそのパス（絶対パス）。
///
/// 初めて起動するときは既存の Factorio の設定（グラフィック・操作など）をコピーして元にする。
/// フォルダを移したり複製したりしても正しい場所を指すよう、`[path]` は毎回書き直す。
fn prepare_config(ctx: LaunchContext<'_>, profile: &Profile) -> Result<PathBuf> {
    let config_dir = absolute(&profile.config_dir())?;
    let path = config_dir.join("config.ini");
    let main_config = ctx.main.map(MainData::config_file);
    let main_ini = match &main_config {
        Some(file) => read_ini(file)?,
        None => None,
    };
    let mut ini = read_ini(&path)?
        .or_else(|| main_ini.clone())
        .unwrap_or_default();

    let read_data = absolute(&ctx.install.root.join("data"))?;
    let write_data = absolute(&profile.dir)?;
    ini.set("path", "read-data", &read_data.to_string_lossy());
    ini.set("path", "write-data", &write_data.to_string_lossy());

    // ブループリントを分けるときは、Steam Cloud での共有も切らないと混ざる
    const CLOUD_KEY: (&str, &str) = ("other", "enable-blueprint-storage-cloud-sync");
    if profile.meta.share_blueprints {
        match main_ini.and_then(|m| m.get(CLOUD_KEY.0, CLOUD_KEY.1).map(str::to_owned)) {
            Some(value) => ini.set(CLOUD_KEY.0, CLOUD_KEY.1, &value),
            None => ini.remove(CLOUD_KEY.0, CLOUD_KEY.1),
        }
    } else {
        ini.set(CLOUD_KEY.0, CLOUD_KEY.1, "false");
    }

    fs_util::write_atomic(&path, ini.to_string().as_bytes())?;
    Ok(path)
}

fn read_ini(path: &Path) -> Result<Option<Ini>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(Ini::parse(&String::from_utf8_lossy(&bytes)))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).at(path),
    }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).at(path)
}

/// そのフォルダを write-data にして Factorio が動いているか。
///
/// Factorio は `.lock` をほかから開けないように掴み続け、ふつうに終われば消す。強制終了では残るので、
/// ファイルがあるかではなく、開けるかどうかで見分ける。
pub fn is_locked(write_data: &Path) -> bool {
    /// ほかのプロセスが使っているために開けない（`ERROR_SHARING_VIOLATION`）
    const SHARING_VIOLATION: i32 = 32;
    match File::open(write_data.join(LOCK_FILE)) {
        Ok(_) => false,
        Err(e) => cfg!(windows) && e.raw_os_error() == Some(SHARING_VIOLATION),
    }
}

impl GameProcess {
    /// すでにそのプロファイルで動いている Factorio を見つける（ランチャーだけ開き直したとき）。
    pub fn attach(profile: &Profile) -> Option<Self> {
        is_locked(&profile.dir).then(|| Self {
            child: None,
            profile_dir: profile.dir.clone(),
            started: Instant::now(),
        })
    }

    /// Factorio が終わるまで待つ。画面とは別のスレッドで呼ぶ。
    pub fn wait(mut self) -> GameExit {
        let mut code = None;
        if let Some(child) = &mut self.child {
            code = child.wait().ok().and_then(|status| status.code());
        }
        while self.wait_for_lock() {
            // 自分を再起動した後のプロセスの終了コードは分からない
            code = None;
            while is_locked(&self.profile_dir) {
                thread::sleep(LOCK_POLL);
            }
        }
        GameExit {
            code,
            elapsed: self.started.elapsed(),
        }
    }

    /// 猶予の間に `.lock` が掴まれたら `true`。
    fn wait_for_lock(&self) -> bool {
        let deadline = Instant::now() + RESTART_GRACE;
        while Instant::now() < deadline {
            if is_locked(&self.profile_dir) {
                return true;
            }
            thread::sleep(LOCK_POLL);
        }
        false
    }
}

/// 異常終了した理由。ログの最後のエラーの行から、時刻を除いたもの。
/// ログが読めないか、エラーの行がなければ `None`。
pub fn crash_reason(log: &Path) -> Option<String> {
    /// 読むのは終わりのこれだけ（Mod が多いとログは大きくなる）
    const TAIL: u64 = 256 * 1024;

    let mut file = File::open(log).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    // エラーの行は「   0.930 Error ModManager.cpp:1762: ...」の形
    String::from_utf8_lossy(&bytes)
        .lines()
        .rev()
        .find_map(|line| {
            let (_time, rest) = line.trim_start().split_once(' ')?;
            rest.starts_with("Error ").then(|| rest.to_owned())
        })
}

/// 終了した後の片付け。共有するファイルを集め、最後に遊んだ日時を終了した時刻にする。
pub fn after_exit(data_dir: &DataDir, profile: &mut Profile) -> Result<()> {
    profile.meta.last_played_at = Some(Timestamp::now());
    profile.save_meta()?;
    if profile.is_standard() {
        return Ok(());
    }
    shared::collect(
        &profile.dir,
        &data_dir.shared_dir(),
        profile.meta.share_blueprints,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InstallSource, ProfileStore};

    struct Setup {
        _tmp: tempfile::TempDir,
        data_dir: DataDir,
        store: ProfileStore,
        install: FactorioInstall,
        main: MainData,
    }

    fn setup() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = DataDir::at(tmp.path().join("launcher"));
        data_dir.ensure().unwrap();
        let root = tmp.path().join("Factorio");
        let main = MainData::at(tmp.path().join("main"));
        fs::create_dir_all(main.config_file().parent().unwrap()).unwrap();
        fs::write(
            main.config_file(),
            "[path]\nread-data=a\nwrite-data=b\n\n[general]\nlocale=ja\n",
        )
        .unwrap();
        Setup {
            store: ProfileStore::new(data_dir.profiles_dir()),
            data_dir,
            install: FactorioInstall {
                exe: root.join("bin").join("x64").join("factorio.exe"),
                root,
                source: InstallSource::Standalone,
                version: None,
                expansions: Vec::new(),
            },
            main,
            _tmp: tmp,
        }
    }

    impl Setup {
        fn ctx(&self) -> LaunchContext<'_> {
            LaunchContext {
                install: &self.install,
                data_dir: &self.data_dir,
                main: Some(&self.main),
            }
        }
    }

    #[test]
    fn config_is_copied_once_and_path_is_always_rewritten() {
        let s = setup();
        let profile = s.store.create("Vanilla").unwrap();
        let path = prepare_config(s.ctx(), &profile).unwrap();
        let ini = read_ini(&path).unwrap().unwrap();
        assert_eq!(ini.get("general", "locale"), Some("ja"));
        assert_eq!(
            ini.get("path", "write-data"),
            Some(profile.dir.to_string_lossy().as_ref())
        );
        assert_eq!(
            ini.get("path", "read-data"),
            Some(s.install.root.join("data").to_string_lossy().as_ref())
        );

        // ゲーム内で変えた設定は残り、複製した先では write-data が複製先を指す
        let mut changed = ini.clone();
        changed.set("general", "locale", "en");
        fs::write(&path, changed.to_string()).unwrap();
        let copy = s.store.duplicate(&profile, "Copy").unwrap();
        let path = prepare_config(s.ctx(), &copy).unwrap();
        let ini = read_ini(&path).unwrap().unwrap();
        assert_eq!(ini.get("general", "locale"), Some("en"));
        assert_eq!(
            ini.get("path", "write-data"),
            Some(copy.dir.to_string_lossy().as_ref())
        );
        // 既存の Factorio の設定は変わらない
        let main = read_ini(&s.main.config_file()).unwrap().unwrap();
        assert_eq!(main.get("path", "write-data"), Some("b"));
    }

    #[test]
    fn separate_blueprints_turn_off_cloud_sync() {
        let s = setup();
        let mut profile = s.store.create("Vanilla").unwrap();
        let key = "enable-blueprint-storage-cloud-sync";
        profile.meta.share_blueprints = false;
        let path = prepare_config(s.ctx(), &profile).unwrap();
        let ini = read_ini(&path).unwrap().unwrap();
        assert_eq!(ini.get("other", key), Some("false"));

        profile.meta.share_blueprints = true;
        let path = prepare_config(s.ctx(), &profile).unwrap();
        assert_eq!(read_ini(&path).unwrap().unwrap().get("other", key), None);
    }

    #[test]
    fn config_without_main_data() {
        let s = setup();
        let profile = s.store.create("Vanilla").unwrap();
        let ctx = LaunchContext {
            main: None,
            ..s.ctx()
        };
        let path = prepare_config(ctx, &profile).unwrap();
        assert!(
            fs::read_to_string(path)
                .unwrap()
                .starts_with("[path]\nwrite-data=")
        );
    }

    #[test]
    fn command_line() {
        let s = setup();
        let args = |target: &LaunchTarget| -> Vec<String> {
            command(&s.install, Some(Path::new("C:/p/config.ini")), target)
                .unwrap()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            args(&LaunchTarget::MainMenu),
            ["--config", "C:/p/config.ini"]
        );
        let save = std::env::temp_dir().join("my base.zip");
        assert_eq!(
            args(&LaunchTarget::Save(save.clone()))[2..],
            ["--load-game".to_owned(), save.display().to_string()]
        );
        let server = |password| {
            LaunchTarget::Server(Server::new("S", "example.com:34197", password).unwrap())
        };
        assert_eq!(
            args(&server(""))[2..],
            ["--mp-connect", "example.com:34197"]
        );
        assert_eq!(
            args(&server("pass word"))[2..],
            [
                "--mp-connect",
                "example.com:34197",
                "--password",
                "pass word"
            ]
        );
        // 標準プロファイルは、いつもの Factorio と同じく何も渡さない
        let plain = command(&s.install, None, &LaunchTarget::MainMenu).unwrap();
        assert_eq!(plain.get_args().count(), 0);

        // スタンドアロン版には Steam の App ID を渡さない
        let has_app_id = |install: &FactorioInstall| {
            command(install, None, &LaunchTarget::MainMenu)
                .unwrap()
                .get_envs()
                .any(|(k, _)| k == "SteamAppId")
        };
        assert!(!has_app_id(&s.install));
        fs::create_dir_all(s.install.exe.parent().unwrap()).unwrap();
        fs::write(s.install.exe.with_file_name("steam_api64.dll"), b"").unwrap();
        assert!(has_app_id(&s.install));
    }

    #[test]
    fn standard_profile_gets_config_only_when_overridden() {
        let mut s = setup();
        s.store.set_standard_dir(Some(s.main.dir().to_owned()));
        let standard = s.store.get(crate::profile::STANDARD_ID).unwrap();
        let normal = s.store.create("Vanilla").unwrap();
        assert!(!needs_config(s.ctx(), &standard));
        assert!(needs_config(s.ctx(), &normal));

        s.main = MainData::overridden_at(s.main.dir());
        assert!(needs_config(s.ctx(), &standard));
        let path = prepare_config(s.ctx(), &standard).unwrap();
        assert_eq!(path, s.main.config_file());
        assert_eq!(
            read_ini(&path).unwrap().unwrap().get("path", "write-data"),
            Some(s.main.dir().to_string_lossy().as_ref())
        );
    }

    #[test]
    fn crash_reason_is_the_last_error_in_the_log() {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("factorio-current.log");
        assert_eq!(crash_reason(&log), None);

        // 読む範囲より長いログでも、終わりのほうを見つける
        let mut text: String = (0..20_000)
            .map(|i| format!("   0.{i} Loading mod m{i} 1.0.0 (data.lua)\n"))
            .collect();
        fs::write(&log, &text).unwrap();
        assert_eq!(crash_reason(&log), None);
        text.push_str("   1.1 Error A.cpp:1: first\n   1.2 a\n");
        text.push_str("   1.4 Error B.cpp:2: last\nstack traceback:\n   1.5 Goodbye\n");
        fs::write(&log, &text).unwrap();
        assert_eq!(crash_reason(&log).as_deref(), Some("Error B.cpp:2: last"));
    }

    #[test]
    fn missing_save_is_an_error() {
        let s = setup();
        let mut profile = s.store.create("Vanilla").unwrap();
        let target = LaunchTarget::Save(profile.saves_dir().join("none.zip"));
        assert!(matches!(
            launch(s.ctx(), &mut profile, &target),
            Err(Error::SaveNotFound(_))
        ));
        assert_eq!(profile.meta.last_played_at, None);
    }

    #[cfg(windows)]
    #[test]
    fn lock_is_detected_only_while_held() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let tmp = tempfile::tempdir().unwrap();
        assert!(!is_locked(tmp.path()));
        let lock = tmp.path().join(LOCK_FILE);
        fs::write(&lock, b"").unwrap();
        assert!(!is_locked(tmp.path()), "残っているだけのファイル");
        let held = File::options()
            .write(true)
            .share_mode(0)
            .open(&lock)
            .unwrap();
        assert!(is_locked(tmp.path()));
        drop(held);
        assert!(!is_locked(tmp.path()));
    }
}
