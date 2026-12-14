//! Steam 本体（クライアント）の状態と起動。
//!
//! Steam 版の Factorio は、Steam が止まっていても `SteamAppId` を付ければ起動できる。ただしそのときは
//! Steam Cloud（ログイン情報・ブループリント・実績）が使われない（DESIGN.md 3 章）。
//! そこで、Steam 版を起動する前に Steam が止まっていれば立ち上げ、ログインが済むまで待つ。

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use crate::{Error, Result, error::IoResultExt};

/// Steam の状態を見に行く間隔。
const POLL: Duration = Duration::from_millis(500);

/// Steam の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientState {
    /// 動いていない
    Stopped,
    /// 動いているが、まだログインしていない
    LoggingIn,
    /// ログインまで済んでいる。調べられないとき（Windows 以外）もこれにする
    Ready,
}

/// 今の Steam の状態。
///
/// Windows では、Steam が書くレジストリ `HKCU\Software\Valve\Steam\ActiveProcess` の
/// `pid`（動いている Steam のプロセス）と `ActiveUser`（ログインしているアカウント）を読む。
pub fn client_state() -> ClientState {
    #[cfg(windows)]
    {
        let key = winreg::HKCU.open_subkey(r"Software\Valve\Steam\ActiveProcess");
        let value = |name: &str| {
            key.as_ref()
                .ok()
                .and_then(|key| key.get_value::<u32, _>(name).ok())
                .unwrap_or(0)
        };
        state_from(value("pid"), value("ActiveUser"))
    }
    #[cfg(not(windows))]
    {
        ClientState::Ready
    }
}

/// レジストリの値から状態を決める。値がなければ 0 として渡す。
#[cfg_attr(not(windows), allow(dead_code))]
fn state_from(pid: u32, active_user: u32) -> ClientState {
    if pid == 0 {
        ClientState::Stopped
    } else if active_user == 0 {
        ClientState::LoggingIn
    } else {
        ClientState::Ready
    }
}

/// Steam を、ウィンドウを出さずに（`-silent`）起動する。
pub fn start_client() -> Result<()> {
    let exe = client_exe().ok_or(Error::SteamNotFound)?;
    let mut command = std::process::Command::new(&exe);
    command.arg("-silent");
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .at(exe)
}

/// `steam.exe` の場所。
fn client_exe() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        // `c:/program files (x86)/steam/steam.exe` のように、小文字・スラッシュ区切りで入っている
        let registered = winreg::HKCU
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|key| key.get_value::<String, _>("SteamExe"))
            .ok()
            .map(|path| PathBuf::from(path.replace('/', r"\")));
        registered
            .into_iter()
            .chain(
                crate::factorio::steam_install_dirs()
                    .into_iter()
                    .map(|dir| dir.join("steam.exe")),
            )
            .find(|path| path.is_file())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Steam が止まっていれば起動し、ログインが済むまで待つ。
///
/// 起動を頼んでから `start_timeout` の間に Steam が動き出さなければ `Ok(false)` を返す。
/// 動き出した後は、ログインの画面で利用者が操作していることがあるので、時間を区切らずに待つ。
/// `cancel` が真になったら [`Error::Cancelled`]。`waiting` には、ログインを待ち始めたら `true` を渡す。
pub fn ensure_running(
    start_timeout: Duration,
    cancel: &AtomicBool,
    waiting: &dyn Fn(bool),
) -> Result<bool> {
    wait_for(
        client_state,
        start_client,
        start_timeout,
        POLL,
        cancel,
        waiting,
    )
}

/// [`ensure_running`] の中身。テストのために、状態の読み取りと起動を差し替えられるようにしてある。
fn wait_for(
    state: impl Fn() -> ClientState,
    start: impl FnOnce() -> Result<()>,
    start_timeout: Duration,
    poll: Duration,
    cancel: &AtomicBool,
    waiting: &dyn Fn(bool),
) -> Result<bool> {
    let mut current = state();
    if current == ClientState::Ready {
        return Ok(true);
    }
    if current == ClientState::Stopped {
        start()?;
    }
    let started = Instant::now();
    let mut told = None;
    loop {
        let logging_in = current == ClientState::LoggingIn;
        if told != Some(logging_in) {
            waiting(logging_in);
            told = Some(logging_in);
        }
        if current == ClientState::Stopped && started.elapsed() >= start_timeout {
            return Ok(false);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        thread::sleep(poll);
        current = state();
        if current == ClientState::Ready {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[test]
    fn state_comes_from_pid_and_user() {
        assert_eq!(state_from(0, 0), ClientState::Stopped);
        // 終わったときに pid だけが消えても、止まっているとみなす
        assert_eq!(state_from(0, 12345), ClientState::Stopped);
        assert_eq!(state_from(4242, 0), ClientState::LoggingIn);
        assert_eq!(state_from(4242, 12345), ClientState::Ready);
    }

    /// 決まった順に状態を返す。最後のものを繰り返す。
    fn states(list: &[ClientState]) -> impl Fn() -> ClientState {
        let list = list.to_vec();
        let next = Cell::new(0);
        move || {
            let i = next.get().min(list.len() - 1);
            next.set(i + 1);
            list[i]
        }
    }

    fn run(
        list: &[ClientState],
        timeout: Duration,
        poll: Duration,
    ) -> (Result<bool>, bool, Vec<bool>) {
        let started = Cell::new(false);
        let told = RefCell::new(Vec::new());
        let result = wait_for(
            states(list),
            || {
                started.set(true);
                Ok(())
            },
            timeout,
            poll,
            &AtomicBool::new(false),
            &|logging_in| told.borrow_mut().push(logging_in),
        );
        (result, started.get(), told.into_inner())
    }

    #[test]
    fn ready_steam_is_left_alone() {
        let (result, started, told) = run(&[ClientState::Ready], Duration::ZERO, Duration::ZERO);
        assert!(result.unwrap());
        assert!(!started);
        assert!(told.is_empty());
    }

    #[test]
    fn stopped_steam_is_started_and_waited_for() {
        use ClientState::*;
        let (result, started, told) = run(
            &[Stopped, Stopped, LoggingIn, LoggingIn, Ready],
            Duration::from_secs(60),
            Duration::ZERO,
        );
        assert!(result.unwrap());
        assert!(started);
        assert_eq!(told, [false, true]);
    }

    #[test]
    fn logging_in_steam_is_not_started_again() {
        use ClientState::*;
        let (result, started, _) = run(&[LoggingIn, Ready], Duration::ZERO, Duration::ZERO);
        assert!(result.unwrap());
        assert!(!started);
    }

    #[test]
    fn gives_up_when_steam_does_not_come_up() {
        let (result, started, _) = run(&[ClientState::Stopped], Duration::ZERO, Duration::ZERO);
        assert!(!result.unwrap());
        assert!(started);
    }

    #[test]
    fn login_is_waited_for_beyond_the_timeout() {
        use ClientState::*;
        // 動き出した後は、時間を過ぎても待ち続ける（1 回待つごとに、区切りの時間を過ぎる）
        let (result, _, _) = run(
            &[Stopped, LoggingIn, LoggingIn, LoggingIn, Ready],
            Duration::from_millis(50),
            Duration::from_millis(60),
        );
        assert!(result.unwrap());
    }

    #[test]
    fn cancel_stops_waiting() {
        let result = wait_for(
            || ClientState::LoggingIn,
            || Ok(()),
            Duration::ZERO,
            Duration::ZERO,
            &AtomicBool::new(true),
            &|_| {},
        );
        assert!(matches!(result, Err(Error::Cancelled)));
    }

    #[test]
    fn failing_to_start_is_an_error() {
        let result = wait_for(
            || ClientState::Stopped,
            || Err(Error::SteamNotFound),
            Duration::from_secs(60),
            Duration::ZERO,
            &AtomicBool::new(false),
            &|_| {},
        );
        assert!(matches!(result, Err(Error::SteamNotFound)));
    }
}
