//! 画面を止めずに、別のスレッドで行う処理。

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;

use crate::app::LauncherApp;

/// 始まってからこの間は、進み具合の表示を出さない。すぐに終わる処理で画面がちらつかないようにする。
const QUIET: Duration = Duration::from_millis(250);

/// 処理が終わった後に画面側で行うこと。
pub type Finish = Box<dyn FnOnce(&mut LauncherApp) + Send>;

/// 進み具合の表示。
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub text: String,
    /// 0〜1。分からないときは `None`。
    pub fraction: Option<f32>,
}

/// 別のスレッドで動いている処理。
pub struct Job {
    pub title: String,
    started: Instant,
    finished: mpsc::Receiver<Finish>,
    handle: JobHandle,
}

/// 処理の側から、進み具合の報告と中止の確認に使う。
#[derive(Clone)]
pub struct JobHandle {
    ctx: egui::Context,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
}

impl JobHandle {
    /// 中止を頼まれたら真になる。
    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }

    pub fn report(&self, text: impl Into<String>, fraction: Option<f32>) {
        *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = Progress {
            text: text.into(),
            fraction,
        };
        self.ctx.request_repaint();
    }
}

impl Job {
    /// `work` を別のスレッドで始める。`work` の戻り値は、終わった後に画面のスレッドで呼ばれる。
    pub fn spawn(
        ctx: &egui::Context,
        title: impl Into<String>,
        work: impl FnOnce(&JobHandle) -> Finish + Send + 'static,
    ) -> Self {
        let (tx, finished) = mpsc::channel();
        let handle = JobHandle {
            ctx: ctx.clone(),
            cancel: Arc::default(),
            progress: Arc::default(),
        };
        let worker = handle.clone();
        thread::spawn(move || {
            // 途中でパニックしても、tx が落ちるので画面側で気付ける
            let repaint = RepaintOnDrop(worker.ctx.clone());
            let finish = work(&worker);
            let _ = tx.send(finish);
            drop(repaint);
        });
        Self {
            title: title.into(),
            started: Instant::now(),
            finished,
            handle,
        }
    }

    /// 終わっていれば、続きを返す。
    pub fn poll(&self) -> Option<Finish> {
        match self.finished.try_recv() {
            Ok(finish) => Some(finish),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Box::new(|app| {
                app.show_error("処理の途中で予期しないエラーが起きました".to_owned());
            })),
        }
    }

    /// 始まったばかりなら、進み具合の表示を出すまでの残り。
    pub fn quiet_for(&self) -> Option<Duration> {
        QUIET
            .checked_sub(self.started.elapsed())
            .filter(|left| !left.is_zero())
    }

    pub fn progress(&self) -> Progress {
        self.handle
            .progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn cancel(&self) {
        self.handle.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.handle.cancel.load(Ordering::Relaxed)
    }
}

/// 終わり方によらず、画面に描き直しを頼む。
struct RepaintOnDrop(egui::Context);

impl Drop for RepaintOnDrop {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}
