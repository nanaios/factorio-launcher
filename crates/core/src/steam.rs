//! Steam 本体（クライアント）の状態と起動。
//!
//! Steam 版の Factorio は、Steam が止まっていても `SteamAppId` を付ければ起動できる。ただしそのときは
//! Steam Cloud（ログイン情報・ブループリント・実績）が使われない（DESIGN.md 3 章）。
//! そこで、Steam 版を起動する前に Steam が止まっていれば立ち上げ、ログインが済むまで待つ。
//!
//! Steam が動いているかは、レジストリだけでなく `steam.exe` のプロセスでも確かめる。
//! レジストリの `pid` は、Steam が自分を更新している間はまだ書かれず、落ちたときには古いまま残るため。

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use crate::{Error, Result, error::IoResultExt};

/// Steam の状態を見に行く間隔。
const POLL: Duration = Duration::from_millis(500);

/// 待っている間に「ログイン待ち」を一度も見ないまま「ログイン済み」になったとき、それが続くのを確かめる時間。
///
/// 前の Steam が後始末できずに終わっていると、新しい Steam は `pid` を書いてから少しの間、前のアカウントを
/// `ActiveUser` に残したままにする（実機で約 0.3 秒。その後 0 になり、ログインが済むとまた 0 以外になる）。
const READY_SETTLE: Duration = Duration::from_secs(3);

/// Steam 本体の実行ファイルの名前。
#[cfg_attr(not(windows), allow(dead_code))]
const CLIENT_EXE: &str = "steam.exe";

/// Steam の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientState {
    /// 動いていない
    Stopped,
    /// `steam.exe` は動いているが、まだ Steam として立ち上がっていない（自分を更新している間など）
    Starting,
    /// 立ち上がっているが、まだログインしていない
    LoggingIn,
    /// ログインまで済んでいる。調べられないとき（Windows 以外）もこれにする
    Ready,
}

/// 今の Steam の状態。
///
/// Windows では、Steam が書くレジストリ `HKCU\Software\Valve\Steam\ActiveProcess` の
/// `pid`（動いている Steam のプロセス）と `ActiveUser`（ログインしているアカウント）を読み、
/// 動いている `steam.exe` のプロセスと突き合わせる。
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
        state_from(
            value("pid"),
            value("ActiveUser"),
            client_processes().as_deref(),
        )
    }
    #[cfg(not(windows))]
    {
        ClientState::Ready
    }
}

/// 動いている `steam.exe` のプロセス ID。プロセスを調べられなければ `None`。
#[cfg(windows)]
fn client_processes() -> Option<Vec<u32>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

    let mut system = System::new().ok()?;
    // 名前と ID だけでよい（プロセスを開いて詳しく調べることはしない）
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    Some(
        system
            .processes()
            .values()
            .filter(|process| process.name().eq_ignore_ascii_case(CLIENT_EXE))
            .map(|process| process.pid().as_u32())
            .collect(),
    )
}

/// レジストリの値と、動いている `steam.exe` のプロセス ID から状態を決める。
///
/// レジストリの値がなければ 0 として渡す。プロセスを調べられなかったときは `clients` を `None` にし、
/// レジストリだけで決める。
#[cfg_attr(not(windows), allow(dead_code))]
fn state_from(pid: u32, active_user: u32, clients: Option<&[u32]>) -> ClientState {
    // 落ちたり PC ごと止まったりすると、終わった Steam の pid がそのまま残る
    let registered = pid != 0 && clients.is_none_or(|clients| clients.contains(&pid));
    if registered {
        if active_user == 0 {
            ClientState::LoggingIn
        } else {
            ClientState::Ready
        }
    } else if clients.is_some_and(|clients| !clients.is_empty()) {
        // 起動したばかりや、自分を更新している間は、まだ pid が書かれていない
        ClientState::Starting
    } else {
        ClientState::Stopped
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
/// `steam.exe` が見えない状態が `start_timeout` 続いたら（起動を頼んでも動き出さない、途中で終わった）
/// `Ok(false)` を返す。`steam.exe` が動いている間は、自分を更新していたり、ログインの画面で利用者が
/// 操作していたりすることがあるので、時間を区切らずに待つ。
/// 待ち始めた後の「ログイン済み」は、その前に「ログイン待ち」を見たときだけすぐに信じる（[`READY_SETTLE`]）。
/// `cancel` が真になったら [`Error::Cancelled`]。`waiting` には、状態が変わるたびにその状態を渡す。
pub fn ensure_running(
    start_timeout: Duration,
    cancel: &AtomicBool,
    waiting: &dyn Fn(ClientState),
) -> Result<bool> {
    wait_for(
        client_state,
        start_client,
        start_timeout,
        READY_SETTLE,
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
    settle: Duration,
    poll: Duration,
    cancel: &AtomicBool,
    waiting: &dyn Fn(ClientState),
) -> Result<bool> {
    let mut current = state();
    if current == ClientState::Ready {
        return Ok(true);
    }
    if current == ClientState::Stopped {
        start()?;
    }
    // 最後に Steam が見えた時刻。起動を頼んだ時刻から数え始める
    let mut seen = Instant::now();
    // 「ログイン待ち」を見たか。見る前の「ログイン済み」は、前の Steam の値が残っているだけかもしれない
    let mut saw_login = false;
    // 「ログイン待ち」を見ないまま「ログイン済み」になった時刻
    let mut ready_since = None;
    let mut told = None;
    loop {
        match current {
            ClientState::Stopped | ClientState::Starting => ready_since = None,
            ClientState::LoggingIn => {
                saw_login = true;
                ready_since = None;
            }
            ClientState::Ready => {
                let since = *ready_since.get_or_insert_with(Instant::now);
                if saw_login || since.elapsed() >= settle {
                    return Ok(true);
                }
            }
        }
        if told != Some(current) {
            waiting(current);
            told = Some(current);
        }
        if current != ClientState::Stopped {
            seen = Instant::now();
        } else if seen.elapsed() >= start_timeout {
            return Ok(false);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        thread::sleep(poll);
        current = state();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[test]
    fn state_comes_from_pid_and_user() {
        let running: &[u32] = &[4242];
        assert_eq!(state_from(0, 0, Some(&[])), ClientState::Stopped);
        // 終わったときに pid だけが消えても、止まっているとみなす
        assert_eq!(state_from(0, 12345, Some(&[])), ClientState::Stopped);
        assert_eq!(state_from(4242, 0, Some(running)), ClientState::LoggingIn);
        assert_eq!(state_from(4242, 12345, Some(running)), ClientState::Ready);
    }

    #[test]
    fn stale_registry_is_not_trusted() {
        // Steam を動かしたまま PC を切ると、終わった Steam の pid とアカウントが残る
        assert_eq!(state_from(12300, 12345, Some(&[])), ClientState::Stopped);
        // その pid がほかのプロセスに使い回されていても、steam.exe でなければ同じ
        assert_eq!(
            state_from(12300, 12345, Some(&[3952])),
            ClientState::Starting
        );
    }

    #[test]
    fn steam_without_pid_is_starting() {
        // 起動したばかりや、自分を更新している間は、steam.exe がいても pid がまだない
        assert_eq!(state_from(0, 0, Some(&[3952])), ClientState::Starting);
        assert_eq!(state_from(0, 0, Some(&[3952, 4000])), ClientState::Starting);
    }

    #[test]
    fn registry_alone_when_processes_are_unknown() {
        assert_eq!(state_from(0, 0, None), ClientState::Stopped);
        assert_eq!(state_from(4242, 0, None), ClientState::LoggingIn);
        assert_eq!(state_from(4242, 12345, None), ClientState::Ready);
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

    /// 状態を `list` の順に返して待つ。`settle` は 0（「ログイン済み」をすぐに信じる）。
    fn run(
        list: &[ClientState],
        timeout: Duration,
        poll: Duration,
    ) -> (Result<bool>, bool, Vec<ClientState>) {
        run_settling(list, timeout, Duration::ZERO, poll)
    }

    fn run_settling(
        list: &[ClientState],
        timeout: Duration,
        settle: Duration,
        poll: Duration,
    ) -> (Result<bool>, bool, Vec<ClientState>) {
        let started = Cell::new(false);
        let told = RefCell::new(Vec::new());
        let result = wait_for(
            states(list),
            || {
                started.set(true);
                Ok(())
            },
            timeout,
            settle,
            poll,
            &AtomicBool::new(false),
            &|state| told.borrow_mut().push(state),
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
            &[Stopped, Stopped, Starting, LoggingIn, LoggingIn, Ready],
            Duration::from_secs(60),
            Duration::ZERO,
        );
        assert!(result.unwrap());
        assert!(started);
        assert_eq!(told, [Stopped, Starting, LoggingIn]);
    }

    #[test]
    fn updating_steam_is_waited_for_beyond_the_timeout() {
        use ClientState::*;
        // 自分を更新している steam.exe は、時間を過ぎても待つ（1 回待つごとに、区切りの時間を過ぎる）
        let (result, started, _) = run(
            &[Stopped, Starting, Starting, Starting, LoggingIn, Ready],
            Duration::from_millis(50),
            Duration::from_millis(60),
        );
        assert!(result.unwrap());
        assert!(started);
    }

    #[test]
    fn short_gap_while_restarting_is_not_giving_up() {
        use ClientState::*;
        // 更新を当てた後、steam.exe が自分を起動し直す間だけ見えなくなる
        let (result, _, _) = run(
            &[Stopped, Starting, Starting, Stopped, Starting, Ready],
            Duration::from_millis(150),
            Duration::from_millis(60),
        );
        assert!(result.unwrap());
    }

    #[test]
    fn gives_up_when_steam_goes_away() {
        use ClientState::*;
        // 動き出した後に終わってしまったら、見えなくなってから区切りの時間で諦める
        let (result, _, told) = run(
            &[Stopped, Starting, Stopped],
            Duration::from_millis(50),
            Duration::from_millis(30),
        );
        assert!(!result.unwrap());
        assert_eq!(told, [Stopped, Starting, Stopped]);
    }

    #[test]
    fn stale_user_is_not_taken_for_login() {
        use ClientState::*;
        // 前の Steam の値が残っていると、新しい Steam が pid を書いた直後は前のアカウントが見え、
        // その後 0 になってから、ログインが済むとまた 0 以外になる（実機の並び）
        let (result, started, told) = run_settling(
            &[Stopped, Starting, Ready, LoggingIn, Ready],
            Duration::from_secs(60),
            Duration::from_secs(60),
            Duration::ZERO,
        );
        assert!(result.unwrap());
        assert!(started);
        assert_eq!(told, [Stopped, Starting, Ready, LoggingIn]);
    }

    #[test]
    fn ready_without_login_is_trusted_once_it_lasts() {
        use ClientState::*;
        // ログインが速くて「ログイン待ち」を見逃しても、「ログイン済み」が続けば信じる
        let settle = Duration::from_millis(50);
        let begun = Instant::now();
        let (result, _, told) = run_settling(
            &[Stopped, Starting, Ready],
            Duration::from_secs(60),
            settle,
            Duration::from_millis(20),
        );
        assert!(result.unwrap());
        assert!(begun.elapsed() >= settle);
        assert_eq!(told, [Stopped, Starting, Ready]);
    }

    #[test]
    fn settling_starts_over_when_ready_is_lost() {
        use ClientState::*;
        // 「ログイン済み」が途切れたら、続いた時間は数え直す
        let poll = Duration::from_millis(30);
        let begun = Instant::now();
        let (result, _, told) = run_settling(
            &[Stopped, Ready, Starting, Ready],
            Duration::from_secs(60),
            Duration::from_millis(50),
            poll,
        );
        assert!(result.unwrap());
        assert_eq!(told, [Stopped, Ready, Starting, Ready]);
        // 数え直さなければ 3 回目、数え直せば 5 回目の待ちの後に信じる
        assert!(begun.elapsed() >= poll * 5);
    }

    #[test]
    fn running_steam_is_not_started_again() {
        use ClientState::*;
        let (result, started, _) = run(&[LoggingIn, Ready], Duration::ZERO, Duration::ZERO);
        assert!(result.unwrap());
        assert!(!started);
        let (result, started, _) = run(&[Starting, Ready], Duration::ZERO, Duration::ZERO);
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
            Duration::ZERO,
            &AtomicBool::new(false),
            &|_| {},
        );
        assert!(matches!(result, Err(Error::SteamNotFound)));
    }
}
