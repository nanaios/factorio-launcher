//! 時間のかかる操作（起動・Mod の追加・取り込み・複製）と、その結果の反映。

use std::{path::PathBuf, time::Duration};

use factorio_launcher_core::{
    Error, FactorioInstall, GameExit, GameProcess, LaunchContext, LaunchTarget, MainData, Profile,
    Result, SaveHeader, Server, format, icon,
    import::{self, ImportOptions},
    launch,
    mods::{Installer, Plan, ProfileMods, Wanted, install, plan, settings},
    portal::Credentials,
    saves,
    steam::{self, ClientState},
};

use super::{LauncherApp, RunningGame, Tab, dialogs::Dialog};
use crate::{
    desktop::{About, Notice, NoticeButton, Signal},
    jobs::{Finish, Job, JobHandle},
};

/// `steam.exe` が見えないまま待つ時間。起動を頼んでも動き出さないか、途中で終わったときに諦める。
/// `steam.exe` が動いている間（自分の更新やログイン）は、時間を区切らずに待つ。
const STEAM_START_TIMEOUT: Duration = Duration::from_secs(60);

/// Mod の更新を裏で調べる処理の名前。
pub(super) const CHECK_MODS: &str = "Mod の更新の確認";

/// 計画を実行する先。
#[derive(Clone)]
pub(super) enum PlanTarget {
    Profile(Profile),
    /// 新しいプロファイルを作り、セーブをコピーしてから入れる
    NewFromSave {
        name: String,
        save: PathBuf,
    },
}

impl LauncherApp {
    /// 操作を止めて進み具合を見せながら、別のスレッドで行う。
    pub(super) fn run_foreground(
        &mut self,
        title: impl Into<String>,
        work: impl FnOnce(&JobHandle) -> Finish + Send + 'static,
    ) {
        self.foreground = Some(Job::spawn(&self.ctx, title, work));
    }

    /// エラーを見せる。利用者が自分で中止したときは何も出さない。
    pub(super) fn report(&mut self, error: Error) {
        match error {
            Error::Cancelled => {}
            Error::NoCredentials | Error::LoginRejected => {
                self.tell_result("Mod Portal にログインしてください", error.to_string());
                self.dialog = Some(Dialog::Login(error.to_string()));
            }
            error => self.show_error(error.to_string()),
        }
    }

    /// ごみ箱に移したものを知らせ、「元に戻す」で `restore` を行う。`then` は、戻せた後にすること。
    pub(super) fn notify_trashed(
        &mut self,
        name: String,
        restore: impl FnOnce() -> Result<()> + Send + 'static,
        then: impl FnOnce(&mut Self) + Send + 'static,
    ) {
        self.notify_removed(name, move |app| {
            // ごみ箱の中を探すのに、時間がかかることがある
            app.run_foreground("元に戻す", move |_| {
                let result = restore();
                Box::new(move |app| match result {
                    Ok(()) => then(app),
                    Err(e) => app.report(e),
                })
            });
        });
    }

    // -----------------------------------------------------------------------
    // 起動

    /// 起動する。有効な Mod に問題があれば、先に確かめる（`ignore_problems` で飛ばす）。
    pub(super) fn play(&mut self, profile: Profile, target: LaunchTarget, ignore_problems: bool) {
        let Some(install) = self.active_install().cloned() else {
            return;
        };
        if self.game.is_some() {
            return self.report(Error::AlreadyRunning);
        }
        if !ignore_problems {
            match ProfileMods::load(&profile, Some(&install)) {
                Ok(mods) => {
                    let problems: Vec<String> = mods
                        .enabled_problems()
                        .iter()
                        .flat_map(|(m, problems)| {
                            problems
                                .iter()
                                .map(|p| format!("{}: {p}", m.info.title))
                                .collect::<Vec<_>>()
                        })
                        .collect();
                    if !problems.is_empty() {
                        self.dialog = Some(Dialog::PlayAnyway {
                            profile,
                            target,
                            problems,
                        });
                        return;
                    }
                }
                Err(e) => return self.report(e),
            }
        }

        if install.is_steam_build() && steam::client_state() != ClientState::Ready {
            return self.start_steam_then_launch(install, profile, target);
        }
        self.launch(&install, profile, &target);
    }

    /// Steam が止まっていれば起動し、ログインを待ってから Factorio を起動する。
    ///
    /// Steam なしでも遊べるが、Steam Cloud（ログイン情報・ブループリント・実績）が使われない。
    /// Steam が動き出さなければ、そのまま起動して知らせる。
    fn start_steam_then_launch(
        &mut self,
        install: FactorioInstall,
        profile: Profile,
        target: LaunchTarget,
    ) {
        self.run_foreground("Steam の起動", move |job| {
            let result = steam::ensure_running(STEAM_START_TIMEOUT, job.cancel_flag(), &|state| {
                let text = match state {
                    ClientState::LoggingIn | ClientState::Ready => "Steam のログインを待っています",
                    ClientState::Stopped | ClientState::Starting => {
                        "Steam が起動するのを待っています"
                    }
                };
                job.report(text, None);
            });
            Box::new(move |app| {
                let without_steam = match result {
                    Ok(true) => None,
                    Err(Error::Cancelled) => return,
                    Ok(false) => Some("Steam なしで Factorio を起動しました".to_owned()),
                    Err(e) => Some(format!("Steam なしで Factorio を起動しました（{e}）")),
                };
                app.launch(&install, profile, &target);
                // 起動すると前の知らせは消えるので、その後に出す
                if let Some(text) = without_steam {
                    app.notify(text);
                }
            })
        });
    }

    /// 起動して、終了を裏で待つ。
    fn launch(&mut self, install: &FactorioInstall, mut profile: Profile, target: &LaunchTarget) {
        let ctx = LaunchContext {
            install,
            data_dir: &self.data_dir,
            main: self.main.as_ref(),
        };
        match launch::launch(ctx, &mut profile, target) {
            Ok(process) => {
                self.toast = None;
                self.watch_game(&profile, process);
                self.reload_profiles();
            }
            Err(e) => {
                if matches!(e, Error::AlreadyRunning) {
                    self.attach_running_game();
                }
                self.report(e);
            }
        }
    }

    /// そのプロファイルで Factorio が動いていれば、Mod を変えられないことを知らせて `true` を返す。
    /// 標準プロファイルはランチャーの外からも起動されるので、ここで確かめ直す。
    pub(super) fn refuse_while_running(&mut self, profile: &Profile) -> bool {
        if self.game.is_none() {
            self.attach_running_game();
        }
        let running = self.is_running(&profile.id);
        if running {
            self.show_error("プレイ中は Mod を変更できません".to_owned());
        }
        running
    }

    /// 終了を裏で待つ。
    pub(super) fn watch_game(&mut self, profile: &Profile, process: GameProcess) {
        let id = profile.id.clone();
        self.game = Some(RunningGame {
            profile_id: id.clone(),
            profile_name: profile.name().to_owned(),
        });
        // 標準プロファイルの Mod は、利用者の操作なしには書き換えない
        let mods_dir = (!profile.is_standard()).then(|| profile.mods_dir());
        let cache = self.cache.clone();
        let job = Job::spawn(&self.ctx, "プレイ中", move |_| {
            let exit = process.wait();
            // Factorio がゲーム内やサーバーとの同期で落とした zip を、キャッシュのハードリンクにそろえる。
            // 容量を減らすためだけのものなので、うまくいかなくても知らせない
            if let Some(dir) = mods_dir {
                let _ = cache.adopt(&dir);
            }
            Box::new(move |app| app.game_exited(&id, &exit))
        });
        self.background.push(job);
    }

    fn game_exited(&mut self, profile_id: &str, exit: &GameExit) {
        self.game = None;
        // 遊んだものがいちばん新しくなっているので、次もそこから始められるようにする
        self.saves_view.forget_choice();
        // 遊んでいる間に名前などを変えているかもしれないので、読み直してから書く
        let result = self
            .store
            .get(profile_id)
            .and_then(|mut profile| launch::after_exit(&self.data_dir, &mut profile));
        self.reload_profiles();
        if let Err(e) = result {
            self.report(e);
        }
        if !exit.is_success()
            && let Some(profile) = self.profiles.iter().find(|p| p.id == profile_id)
        {
            let name = profile.name().to_owned();
            let log = profile.log_file();
            let code = exit.code.unwrap_or_default();
            let reason = launch::crash_reason(&log);
            let open_log = Signal::OpenLog(profile_id.to_owned());
            self.tell(Notice {
                about: About::Game,
                title: "Factorio が異常終了しました".to_owned(),
                body: match &reason {
                    Some(reason) => format!("{name}\n{reason}"),
                    None => format!("{name}\n終了コード {code}"),
                },
                button: log
                    .is_file()
                    .then_some(NoticeButton::Signal("ログを開く", open_log)),
            });
            self.dialog = Some(Dialog::GameFailed { code, log, reason });
        }
    }

    // -----------------------------------------------------------------------
    // Mod の追加・更新

    /// 手元の zip を追加する。
    pub(super) fn add_local_mods(&mut self, profile: &Profile, paths: Vec<PathBuf>) {
        if self.refuse_while_running(profile) {
            return;
        }
        let Ok(mut mods) = self.mods.clone() else {
            return;
        };
        let cache = self.cache.clone();
        self.run_foreground("Mod の追加", move |job| {
            let mut added = Vec::new();
            let mut errors = Vec::new();
            let count = paths.len();
            for (i, path) in paths.iter().enumerate() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                job.report(name, fraction(i as u64, count as u64));
                match cache.add(path).and_then(|cached| {
                    mods.add(&cached)?;
                    Ok(cached)
                }) {
                    Ok(cached) => added.push(cached.info.title.clone()),
                    Err(e) => errors.push(e.to_string()),
                }
            }
            Box::new(move |app| {
                app.reload_mods();
                if !added.is_empty() {
                    app.notify(format!("{} を追加しました", summarize(&added)));
                }
                if !errors.is_empty() {
                    app.show_error(errors.join("\n"));
                }
            })
        });
    }

    /// Mod Portal から入れる（入っていれば更新する）。依存関係を調べ、必要なら確認を出す。
    pub(super) fn install_from_portal(&mut self, profile: Profile, names: Vec<String>) {
        if self.refuse_while_running(&profile) {
            return;
        }
        let Some(factorio) = self.factorio_version() else {
            return self.show_error("Factorio のバージョンが分かりません".to_owned());
        };
        let Ok(mods) = self.mods.clone() else {
            return;
        };
        let portal = self.portal.clone();
        self.run_foreground("依存関係の確認", move |job| {
            let wanted: Vec<Wanted> = names.into_iter().map(Wanted::latest).collect();
            let plan = plan::resolve(&wanted, &mods, factorio, |name| {
                check_cancel(job)?;
                job.report(name, None);
                portal.details(name)
            });
            Box::new(move |app| match plan {
                Ok(plan) => app.confirm_plan(PlanTarget::Profile(profile), plan),
                Err(e) => app.report(e),
            })
        });
    }

    /// プロファイルの Mod をセーブに合わせる。
    pub(super) fn match_mods_to_save(&mut self, profile: Profile, save: PathBuf) {
        if self.refuse_while_running(&profile) {
            return;
        }
        let Ok(mods) = self.mods.clone() else {
            return;
        };
        self.plan_for_save(PlanTarget::Profile(profile), mods, save);
    }

    /// セーブと同じ Mod を入れた、新しいプロファイルを作る。
    pub(super) fn create_from_save(&mut self, name: String, save: PathBuf) {
        // まだないフォルダを読んで、Mod が 1 つもない状態から計画を立てる
        let empty = self.data_dir.root().join("profiles").join(".none");
        match ProfileMods::load_dir(&empty, self.active_install()) {
            Ok(mods) => {
                let target = PlanTarget::NewFromSave {
                    name,
                    save: save.clone(),
                };
                self.plan_for_save(target, mods, save);
            }
            Err(e) => self.report(e),
        }
    }

    fn plan_for_save(&mut self, target: PlanTarget, mods: ProfileMods, save: PathBuf) {
        let Some(factorio) = self.factorio_version() else {
            return self.show_error("Factorio のバージョンが分かりません".to_owned());
        };
        let portal = self.portal.clone();
        let cache = self.cache.clone();
        let local: Vec<PathBuf> = self.main.iter().map(MainData::mods_dir).collect();
        self.run_foreground("セーブの Mod の確認", move |job| {
            let plan = SaveHeader::read(&save).and_then(|header| {
                plan::match_save(&header, &mods, factorio, &cache, &local, |name| {
                    check_cancel(job)?;
                    job.report(name, None);
                    portal.details(name)
                })
            });
            Box::new(move |app| match plan {
                Ok(plan) => app.confirm_plan(target, plan),
                Err(e) => app.report(e),
            })
        });
    }

    /// 頼まれたとおりのものだけを入れるならそのまま進め、ほかにも変わるものがあれば確認を出す。
    fn confirm_plan(&mut self, target: PlanTarget, plan: Plan) {
        if plan.is_empty() && plan.problems.is_empty() {
            self.notify("変更が必要な Mod はありません");
            return;
        }
        let is_simple = plan.problems.is_empty()
            && match target {
                PlanTarget::Profile(_) => {
                    plan.recommended.is_empty()
                        && plan.enable.is_empty()
                        && plan.enable_only.is_none()
                        && plan.mods.iter().all(|m| m.required_by.is_none())
                }
                // Mod を使っていないセーブなら、確かめることがない
                PlanTarget::NewFromSave { .. } => plan.mods.is_empty(),
            };
        if is_simple {
            self.run_plan(target, plan);
        } else {
            let mut enable = plan.enable.clone();
            let mut disable = Vec::new();
            if let (PlanTarget::Profile(_), Some(names), Ok(mods)) =
                (&target, &plan.enable_only, &self.mods)
            {
                let (on, off) = mods.enable_only_changes(names);
                enable.extend(on);
                enable.sort();
                enable.dedup();
                disable = off;
            }
            self.tell_result("Mod の変更を確認してください", "");
            self.dialog = Some(Dialog::ConfirmPlan {
                target,
                plan,
                enable,
                disable,
            });
        }
    }

    /// 計画を実行する。
    pub(super) fn run_plan(&mut self, target: PlanTarget, plan: Plan) {
        // 確認のダイアログを開いている間に起動されているかもしれない
        if let PlanTarget::Profile(profile) = &target
            && self.refuse_while_running(profile)
        {
            return;
        }
        let portal = self.portal.clone();
        let cache = self.cache.clone();
        let store = self.store.clone();
        let install = self.active_install().cloned();
        let data_dir = self.data_dir.clone();
        let main = self.main.clone();
        self.run_foreground("Mod の導入", move |job| {
            let credentials = Credentials::find(&data_dir, main.as_ref());
            let installer = Installer {
                portal: &portal,
                cache: &cache,
                credentials: credentials.as_ref(),
            };
            let run = |profile: &Profile| -> Result<()> {
                let mut mods = ProfileMods::load(profile, install.as_ref())?;
                installer.run(&plan, &mut mods, &|p| report(job, &p), job.cancel_flag())
            };
            match target {
                PlanTarget::Profile(profile) => {
                    let result = run(&profile);
                    let titles: Vec<String> = plan.mods.iter().map(|m| m.title.clone()).collect();
                    Box::new(move |app| {
                        app.reload_mods();
                        match result {
                            // 有効/無効だけなら、一覧を見れば分かる
                            Ok(()) if titles.is_empty() => {}
                            Ok(()) => {
                                app.notify(format!("{} を入れました", summarize(&titles)));
                            }
                            Err(e) => app.report(e),
                        }
                    })
                }
                PlanTarget::NewFromSave { name, save } => {
                    let result = store.create(&name).and_then(|profile| {
                        let filled = saves::copy_into(&save, &profile.saves_dir())
                            .and_then(|_| run(&profile));
                        // 途中で失敗したら、中途半端なプロファイルを残さない
                        or_delete(&store, profile, filled)
                    });
                    Box::new(move |app| app.after_created(result, Tab::Mods))
                }
            }
        });
    }

    /// 開いているプロファイルの Mod に、新しいバージョンがないか裏で調べる。
    pub(super) fn check_mod_updates(&mut self, profile: &Profile) {
        let (Some(factorio), Ok(mods)) = (self.factorio_version(), &self.mods) else {
            return;
        };
        let names: Vec<String> = mods.mods().iter().map(|m| m.info.name.clone()).collect();
        let portal = self.portal.clone();
        let id = profile.id.clone();
        let job = Job::spawn(&self.ctx, CHECK_MODS, move |_| {
            let result = portal.latest_releases(&names, factorio);
            Box::new(move |app| {
                let (Ok(mods), true) = (&app.mods, app.selected.as_ref() == Some(&id)) else {
                    return;
                };
                match result {
                    Ok(latest) => {
                        app.mod_updates = latest
                            .into_iter()
                            .map(|(name, release)| (name, release.version))
                            .filter(|(name, v)| mods.version_of(name).is_some_and(|now| now < *v))
                            .collect();
                        // 更新があれば、一覧と「すべて更新」のボタンに出る
                        if app.mod_updates.is_empty() {
                            app.notify("Mod はすべて最新です");
                        }
                    }
                    Err(e) => app.report(e),
                }
            })
        });
        self.background.push(job);
    }

    // -----------------------------------------------------------------------
    // プロファイルとセーブ

    pub(super) fn duplicate_profile(&mut self, source: Profile, name: String) {
        let store = self.store.clone();
        self.run_foreground("プロファイルの複製", move |_| {
            let result = store.duplicate(&source, &name);
            Box::new(move |app| app.after_created(result, Tab::Mods))
        });
    }

    /// Mod 設定をほかのプロファイルに写す。確認は出さず、元に戻せるようにする。
    pub(super) fn copy_mod_settings(&mut self, from: &Profile, to: &Profile) {
        if self.refuse_while_running(to) {
            return;
        }
        match settings::copy(from, to) {
            Ok(backup) => {
                let to = to.clone();
                let text = format!("「{}」に Mod 設定をコピーしました", to.name());
                self.notify_changed(text, move |app| {
                    // 戻すまでの間に起動されているかもしれない
                    if app.refuse_while_running(&to) {
                        return;
                    }
                    if let Err(e) = backup.restore() {
                        app.report(e);
                    }
                });
            }
            Err(e) => self.report(e),
        }
    }

    /// 選んだ画像をプロファイルのアイコンにする。読めない画像なら、設定のダイアログにその旨を出す。
    pub(super) fn change_icon(&mut self, mut profile: Profile, image: PathBuf) {
        let store = self.store.clone();
        self.run_foreground("アイコンの変更", move |_| {
            let result = icon::from_file(&image)
                .and_then(|png| store.set_icon(&mut profile, Some(png.as_slice())));
            Box::new(move |app| {
                app.reload_profiles();
                let error = result.err().map(|e| e.to_string());
                match (&mut app.dialog, error) {
                    (Some(Dialog::ProfileSettings { icon_error, .. }), error) => {
                        *icon_error = error;
                    }
                    (_, Some(error)) => app.show_error(error),
                    (_, None) => {}
                }
            })
        });
    }

    /// アイコンの画像を外し、名前の頭文字に戻す。確認は出さず、元に戻せるようにする。
    pub(super) fn remove_icon(&mut self, mut profile: Profile) {
        let removed = std::fs::read(profile.icon_file());
        if let Err(e) = self.store.set_icon(&mut profile, None) {
            return self.show_error(e.to_string());
        }
        self.reload_profiles();
        if let Some(Dialog::ProfileSettings { icon_error, .. }) = &mut self.dialog {
            *icon_error = None;
        }
        if let Ok(png) = removed {
            self.notify_removed("アイコンの画像", move |app| {
                if let Err(e) = app.store.set_icon(&mut profile, Some(png.as_slice())) {
                    app.show_error(e.to_string());
                }
                app.reload_profiles();
            });
        }
    }

    /// サーバーを登録した、Mod のない新しいプロファイルを作る。Mod は、つなぐときに Factorio が合わせる。
    pub(super) fn create_for_server(&mut self, name: &str, server: &Server) {
        let result = self.store.create(name).and_then(|mut profile| {
            let filled = server
                .copy()
                .and_then(|server| self.store.add_server(&mut profile, server));
            or_delete(&self.store, profile, filled)
        });
        self.after_created(result, Tab::Saves);
    }

    /// 既存の Factorio のデータから、新しいプロファイルを作る。
    pub(super) fn create_from_main(&mut self, name: String, options: ImportOptions) {
        let Some(main) = self.main.clone() else {
            return;
        };
        let store = self.store.clone();
        let cache = self.cache.clone();
        self.run_foreground("既存のデータの取り込み", move |job| {
            let mut skipped = Vec::new();
            let result = store.create(&name).and_then(|profile| {
                let imported = run_import(job, &main, &profile, &cache, &options);
                let imported = imported.map(|s| skipped = s);
                or_delete(&store, profile, imported)
            });
            Box::new(move |app| {
                app.after_created(result, Tab::Mods);
                app.report_skipped(&skipped);
            })
        });
    }

    /// 既存の Factorio のデータを、今あるプロファイルに足す。
    pub(super) fn import_into(&mut self, profile: Profile, options: ImportOptions) {
        let Some(main) = self.main.clone() else {
            return;
        };
        let cache = self.cache.clone();
        self.run_foreground("既存のデータの取り込み", move |job| {
            let result = run_import(job, &main, &profile, &cache, &options);
            Box::new(move |app| {
                app.reload_contents();
                match result {
                    Ok(skipped) => app.report_skipped(&skipped),
                    Err(e) => app.report(e),
                }
            })
        });
    }

    fn report_skipped(&mut self, skipped: &[String]) {
        if !skipped.is_empty() {
            self.show_error(format!(
                "読めなかった Mod は取り込んでいません。\n{}",
                skipped.join("\n")
            ));
        }
    }

    /// 作ったプロファイルを開く。
    pub(super) fn after_created(&mut self, result: Result<Profile>, tab: Tab) {
        self.reload_profiles();
        match result {
            Ok(profile) => {
                self.tab = tab;
                self.open_profile(profile.id);
            }
            Err(e) => self.report(e),
        }
    }

    /// プロファイルをごみ箱に移す。ごみ箱に入らないときは、完全に消すかを確かめる。
    pub(super) fn delete_profile(&mut self, profile: Profile) {
        match self.store.move_to_trash(&profile) {
            Ok(()) => {
                self.reload_profiles();
                let store = self.store.clone();
                self.notify_trashed(
                    profile.name().to_owned(),
                    move || store.restore_from_trash(&profile),
                    Self::reload_profiles,
                );
            }
            Err(Error::Trash { message, .. }) => {
                self.dialog = Some(Dialog::DeleteForever {
                    profile,
                    reason: message,
                });
            }
            Err(e) => self.report(e),
        }
    }
}

/// 中身を入れるのに失敗したら、作りかけのプロファイルを消す。
fn or_delete(
    store: &factorio_launcher_core::ProfileStore,
    profile: Profile,
    filled: Result<()>,
) -> Result<Profile> {
    match filled {
        Ok(()) => Ok(profile),
        Err(e) => {
            store.delete(&profile)?;
            Err(e)
        }
    }
}

fn run_import(
    job: &JobHandle,
    main: &MainData,
    profile: &Profile,
    cache: &factorio_launcher_core::mods::ModCache,
    options: &ImportOptions,
) -> Result<Vec<String>> {
    import::import(
        main,
        profile,
        cache,
        options,
        &|done, count| {
            job.report(
                format!("{done} / {count}"),
                fraction(done as u64, count as u64),
            );
        },
        job.cancel_flag(),
    )
}

fn check_cancel(job: &JobHandle) -> Result<()> {
    if job.cancel_flag().load(std::sync::atomic::Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// ダウンロードの進み具合。棒は全体の進みを表す。
fn report(job: &JobHandle, p: &install::Progress) {
    let current = p.total.and_then(|total| fraction(p.received, total));
    #[expect(clippy::cast_precision_loss, reason = "表示用なので丸めてよい")]
    let whole = (p.index as f32 + current.unwrap_or(0.0)) / p.count.max(1) as f32;
    let size = match p.total {
        Some(total) => format!(
            "（{} / {}）",
            format::file_size(p.received),
            format::file_size(total)
        ),
        None => String::new(),
    };
    job.report(
        format!("{} / {}　{}{size}", p.index + 1, p.count, p.title),
        Some(whole),
    );
}

pub(super) fn fraction(done: u64, total: u64) -> Option<f32> {
    #[expect(clippy::cast_precision_loss, reason = "表示用なので丸めてよい")]
    (total > 0).then(|| done as f32 / total as f32)
}

/// 「A」「A ほか 2 個」の形にまとめる。
fn summarize(titles: &[String]) -> String {
    match titles {
        [] => String::new(),
        [one] => one.clone(),
        [first, rest @ ..] => format!("{first} ほか {} 個", rest.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_titles() {
        let titles: Vec<String> = ["A", "B", "C"].map(str::to_owned).to_vec();
        assert_eq!(summarize(&titles[..1]), "A");
        assert_eq!(summarize(&titles), "A ほか 2 個");
        assert_eq!(fraction(1, 0), None);
        assert_eq!(fraction(1, 2), Some(0.5));
    }
}
