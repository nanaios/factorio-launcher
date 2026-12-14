//! 同じデータフォルダを使うランチャーを、1 つだけにする。
//!
//! 2 つ目を起動したら、動いているほうに合図を送って終わる。合図は名前付きパイプ（Windows 以外ではソケット）で送る。
//! 待ち受けの名前は 1 つしか取れないので、どちらが先かもこれで決まる。名前はデータフォルダの場所から作るので、
//! 開発用のデータで動かしているランチャーと、インストールしたものは、別々に動く。

use std::{
    fmt::Write as _,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    thread,
    time::{Duration, Instant},
};

use interprocess::local_socket::{
    GenericNamespaced, Listener, ListenerOptions, Name, Stream, prelude::*,
};
use sha1::{Digest as _, Sha1};

use crate::DataDir;

/// 動いているランチャーが終わるのを待つ時間。
const QUIT_TIMEOUT: Duration = Duration::from_secs(10);

/// 動いているランチャーへの合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// ウィンドウを出す
    Show,
    /// 終わる
    Quit,
}

impl Request {
    fn as_line(self) -> &'static str {
        match self {
            Self::Show => "show\n",
            Self::Quit => "quit\n",
        }
    }

    fn parse(line: &str) -> Option<Self> {
        [Self::Show, Self::Quit]
            .into_iter()
            .find(|request| request.as_line().trim_end() == line.trim_end())
    }
}

/// いちばん先に動いたランチャーの印。[`listen`](Self::listen) を呼ぶと、合図を受け取り始める。
pub struct FirstInstance(Listener);

impl FirstInstance {
    /// 別のスレッドで、合図を待ち続ける。ランチャーが終わるまでやめない。
    pub fn listen(self, on_request: impl Fn(Request) + Send + 'static) {
        thread::spawn(move || {
            for stream in self.0.incoming().flatten() {
                let mut line = String::new();
                // 何も書かずに長い文を送り続けられても困らないよう、読む長さを限る
                let read = BufReader::new(stream.take(16)).read_line(&mut line);
                if let (Ok(_), Some(request)) = (read, Request::parse(&line)) {
                    on_request(request);
                }
            }
        });
    }
}

/// いちばん先に動いたランチャーなら印を返す。もう動いていれば、そちらのウィンドウを出してもらって `None` を返す。
///
/// 動いているほうに合図を送れないとき（管理者として動いているなど）は、エラーになる。
pub fn claim_or_show(data_dir: &DataDir) -> io::Result<Option<FirstInstance>> {
    let name = name_of(data_dir)?;
    let mut result = Ok(None);
    // 動いていたほうがちょうど終わるところだと、名前は取れず、合図も送れない。少し待ってやり直す
    for _ in 0..10 {
        if let Some(first) = claim(name.borrow())? {
            return Ok(Some(first));
        }
        result = send(name.borrow(), Request::Show).map(|()| None);
        if result.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    result
}

/// 動いているランチャーがあれば終わらせ、終わるまで待つ。終わったか、もともと動いていなければ `true`。
pub fn quit_running(data_dir: &DataDir) -> io::Result<bool> {
    let name = name_of(data_dir)?;
    let deadline = Instant::now() + QUIT_TIMEOUT;
    let mut asked = false;
    loop {
        // 名前が取れたら、誰も待ち受けていない。取ったものはすぐに手放す
        if claim(name.borrow())?.is_some() {
            return Ok(true);
        }
        if !asked {
            asked = send(name.borrow(), Request::Quit).is_ok();
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// 待ち受けの名前を取る。もう使われていれば `None`。
fn claim(name: Name<'_>) -> io::Result<Option<FirstInstance>> {
    match ListenerOptions::new().name(name).create_sync() {
        Ok(listener) => Ok(Some(FirstInstance(listener))),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => Ok(None),
        // Windows では、使われている名前を取ろうとすると、アクセス拒否になる
        Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => Ok(None),
        Err(e) => Err(e),
    }
}

fn send(name: Name<'_>, request: Request) -> io::Result<()> {
    let mut stream = Stream::connect(name)?;
    stream.write_all(request.as_line().as_bytes())?;
    stream.flush()
}

/// データフォルダの場所ごとに決まる、待ち受けの名前。
fn name_of(data_dir: &DataDir) -> io::Result<Name<'static>> {
    // 書き方だけが違う同じ場所を、同じものとして扱う
    let root = data_dir
        .root()
        .canonicalize()
        .or_else(|_| std::path::absolute(data_dir.root()))?;
    let mut name = "factorio-launcher-".to_owned();
    for byte in Sha1::digest(root.to_string_lossy().to_lowercase()) {
        let _ = write!(name, "{byte:02x}");
    }
    name.to_ns_name::<GenericNamespaced>()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn second_launch_shows_the_first() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = DataDir::at(tmp.path());
        let first = claim_or_show(&data_dir).unwrap().unwrap();
        let (sender, requests) = mpsc::channel();
        first.listen(move |request| sender.send(request).unwrap());

        // 何度起動しても、2 つ目は動かない
        for _ in 0..3 {
            assert!(claim_or_show(&data_dir).unwrap().is_none());
            let request = requests.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(request, Request::Show);
        }
    }

    #[test]
    fn other_data_folders_are_independent() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let first = claim_or_show(&DataDir::at(a.path())).unwrap();
        let second = claim_or_show(&DataDir::at(b.path())).unwrap();
        assert!(first.is_some() && second.is_some());
    }

    #[test]
    fn quit_waits_until_the_first_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = DataDir::at(tmp.path());
        // 動いていなければ、何もしない
        assert!(quit_running(&data_dir).unwrap());

        let first = claim_or_show(&data_dir).unwrap().unwrap();
        let running = thread::spawn(move || {
            let stream = first.0.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            thread::sleep(Duration::from_millis(200));
            drop(first);
            Request::parse(&line)
        });
        assert!(quit_running(&data_dir).unwrap());
        assert_eq!(running.join().unwrap(), Some(Request::Quit));
        assert!(claim_or_show(&data_dir).unwrap().is_some());
    }

    #[test]
    fn unknown_lines_are_ignored() {
        assert_eq!(Request::parse("show\n"), Some(Request::Show));
        assert_eq!(Request::parse("quit"), Some(Request::Quit));
        assert_eq!(Request::parse(""), None);
        assert_eq!(Request::parse("show me"), None);
    }
}
