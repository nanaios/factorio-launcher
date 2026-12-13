//! Mod Portal から Mod を探す画面。メインの画面に重ねて大きく開く。

use std::{collections::HashMap, sync::Arc, time::Duration};

use eframe::egui::{
    self, Align, Label, Layout, RichText, ScrollArea, Sense, TextStyle, Ui, Vec2, vec2,
};
use factorio_launcher_core::{
    Version, format,
    mods::DependencyKind,
    portal::{Catalog, CatalogMod, ModDetails, Portal, SortBy},
};

use super::LauncherApp;
use crate::{
    icons::{self, Icon},
    jobs::Job,
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, FButton, deep_panel, dialog, dropdown, heading, list_row, search_field, weak},
};

const ROW_HEIGHT: f32 = 50.0;
const DETAIL_WIDTH: f32 = 340.0;
const THUMBNAIL_SIZE: f32 = 96.0;

/// 一覧のキャッシュを使い続ける時間。「再読み込み」で取り直せる。
const CATALOG_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// 分類の絞り込み。`internal` はほかの Mod に必要とされて入るライブラリ。
const CATEGORIES: [(Option<&str>, &str); 9] = [
    (None, "すべての分類"),
    (Some("content"), "コンテンツ追加"),
    (Some("overhaul"), "大規模な改変"),
    (Some("tweaks"), "微調整"),
    (Some("utilities"), "便利機能"),
    (Some("scenarios"), "シナリオ"),
    (Some("mod-packs"), "Mod パック"),
    (Some("localizations"), "翻訳"),
    (Some("internal"), "ライブラリ"),
];

const SORTS: [(SortBy, &str); 3] = [
    (SortBy::Relevance, "人気順"),
    (SortBy::Updated, "更新が新しい順"),
    (SortBy::Name, "名前順"),
];

/// 開いている間の状態。
pub(super) struct PortalView {
    query: String,
    category: Option<&'static str>,
    sort: SortBy,
    /// 絞り込みの結果と、そのときの条件（変わったときだけ検索し直す）
    hits: Vec<usize>,
    searched: Option<(String, Option<&'static str>, SortBy)>,
    selected: Option<String>,
    /// 取得中のものは `None`
    details: HashMap<String, Option<Result<Arc<ModDetails>, String>>>,
    catalog_error: Option<String>,
    /// Mod Portal にログインしている（ダウンロードに要る）
    logged_in: bool,
    focused: bool,
}

impl LauncherApp {
    pub(super) fn open_portal(&mut self) {
        self.portal_view = Some(PortalView {
            query: String::new(),
            category: None,
            sort: SortBy::default(),
            hits: Vec::new(),
            searched: None,
            selected: None,
            details: HashMap::new(),
            catalog_error: None,
            logged_in: self.account().is_some(),
            focused: false,
        });
        self.load_catalog(CATALOG_MAX_AGE);
    }

    fn load_catalog(&mut self, max_age: Duration) {
        let Some(factorio) = self.factorio_version() else {
            if let Some(view) = &mut self.portal_view {
                view.catalog_error = Some("Factorio のバージョンが分かりません".to_owned());
            }
            return;
        };
        self.catalog = None;
        let portal = self.portal.clone();
        let job = Job::spawn(&self.ctx, "Mod の一覧", move |_| {
            let result = portal.catalog(factorio, max_age);
            Box::new(move |app| {
                let error = match result {
                    Ok(catalog) => {
                        app.catalog = Some(Arc::new(catalog));
                        None
                    }
                    Err(e) => Some(e.to_string()),
                };
                if let Some(view) = &mut app.portal_view {
                    view.searched = None;
                    view.catalog_error = error;
                }
            })
        });
        self.background.push(job);
    }

    fn load_details(&mut self, view: &mut PortalView, name: &str) {
        if view.details.contains_key(name) {
            return;
        }
        view.details.insert(name.to_owned(), None);
        let portal = self.portal.clone();
        let name = name.to_owned();
        let job = Job::spawn(&self.ctx, "Mod の詳細", move |_| {
            let result = portal.details(&name).map(Arc::new);
            Box::new(move |app| {
                if let Some(view) = &mut app.portal_view {
                    view.details
                        .insert(name, Some(result.map_err(|e| e.to_string())));
                }
            })
        });
        self.background.push(job);
    }

    pub(super) fn show_portal(&mut self, ctx: &egui::Context) {
        // 状態を取り出して描き、閉じなければ戻す
        let Some(mut view) = self.portal_view.take() else {
            return;
        };
        let screen = ctx.content_rect().size();
        let width = (screen.x - 80.0).clamp(640.0, 1100.0);
        let height = (screen.y - 170.0).max(280.0);
        let mut back = false;
        let mut log_in = false;
        let mut install = None;
        let ((), close) = dialog(ctx, "portal", "Mod を探す", width, |ui| {
            self.portal_toolbar(ui, &mut view);
            ui.add_space(8.0);
            let size = vec2(ui.available_width(), height);
            let [mut left, mut right] = widgets::split(ui, size, DETAIL_WIDTH, 12.0);
            self.portal_list(&mut left, &mut view, height);
            widgets::shallow_panel(&mut right, 12, |ui| {
                let inner = height - 24.0;
                ui.set_max_height(inner);
                ui.set_min_size(ui.available_size());
                install = self.portal_details(ui, &mut view, inner);
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                back = ui.add(FButton::new("戻る").back()).clicked();
                let status = match &self.catalog {
                    Some(catalog) => format!(
                        "{} / {}",
                        format::count(view.hits.len() as u64),
                        format::count(catalog.mods.len() as u64)
                    ),
                    None => String::new(),
                };
                ui.label(weak(status));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !view.logged_in {
                        log_in = self.login_button(ui);
                        ui.colored_label(color::WARNING, "未ログイン");
                    }
                    let width = ui.available_width();
                    if width > 8.0 {
                        widgets::drag_filler(ui, vec2(width, 32.0), false);
                    }
                });
            });
        });
        if log_in {
            return self.play_to_log_in();
        }

        // 手前にほかのダイアログがあるときの Esc で、こちらまで閉じないようにする
        let covered = self.dialog.is_some() || self.foreground.is_some();
        if back || (close && !covered) {
            return;
        }
        self.portal_view = Some(view);
        if let Some(name) = install
            && let Some(profile) = self.selected_profile().cloned()
        {
            self.install_from_portal(profile, vec![name]);
        }
    }

    fn portal_toolbar(&mut self, ui: &mut Ui, view: &mut PortalView) {
        ui.horizontal(|ui| {
            let edit = search_field(ui, &mut view.query, "Mod の検索", 260.0);
            if !view.focused {
                edit.request_focus();
                view.focused = true;
            }
            dropdown(ui, &mut view.category, &CATEGORIES);
            dropdown(ui, &mut view.sort, &SORTS);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let loading = self.catalog.is_none() && view.catalog_error.is_none();
                let reload = FButton::icon(Icon::Refresh, "再読み込み");
                if ui.add_enabled(!loading, reload).clicked() {
                    view.catalog_error = None;
                    view.searched = None;
                    view.details.clear();
                    self.load_catalog(Duration::ZERO);
                }
            });
        });
    }

    fn portal_list(&mut self, ui: &mut Ui, view: &mut PortalView, height: f32) {
        let catalog = self.catalog.clone();
        if let Some(catalog) = &catalog {
            view.search(catalog);
        }
        deep_panel(ui, Backdrop::Frame, 0, |ui| {
            ui.set_min_size(vec2(ui.available_width(), height));
            ui.spacing_mut().item_spacing.y = 0.0;
            let Some(catalog) = catalog else {
                if let Some(e) = &view.catalog_error {
                    ui.add_space(height * 0.4);
                    ui.vertical_centered(|ui| ui.colored_label(color::ERROR, e));
                } else {
                    widgets::paint_spinner(ui, ui.max_rect());
                }
                return;
            };
            if view.hits.is_empty() {
                widgets::paint_empty(ui, ui.max_rect(), Icon::Search);
                return;
            }
            let hits = std::mem::take(&mut view.hits);
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink(false)
                // 条件を変えたら先頭に戻す
                .id_salt((&view.query, view.category, view.sort as u8))
                .show_rows(ui, ROW_HEIGHT, hits.len(), |ui, rows| {
                    for &i in &hits[rows] {
                        let m = &catalog.mods[i];
                        let selected = view.selected.as_ref() == Some(&m.name);
                        if self.portal_row(ui, m, selected) {
                            view.selected = Some(m.name.clone());
                        }
                    }
                });
            view.hits = hits;
        });
    }

    /// 1 行。押されたら `true`。
    fn portal_row(&self, ui: &mut Ui, m: &CatalogMod, selected: bool) -> bool {
        let row = list_row(ui, ROW_HEIGHT, selected, &m.title);
        // 入っているものには、右端に印を付ける
        let state = self.installed_version(&m.name).map(|installed| {
            if installed < m.latest_release.version {
                Icon::Update
            } else {
                Icon::Check
            }
        });
        let state_width = if state.is_some() { 30.0 } else { 0.0 };
        if let Some(icon) = state {
            let color = if row.highlighted {
                color::TEXT_ON_LIGHT
            } else {
                color::SUCCESS
            };
            let center = row.rect.right_top() + vec2(-18.0, 16.0);
            let square = egui::Rect::from_center_size(center, Vec2::splat(14.0));
            icons::paint(ui.painter(), square, icon, color);
        }
        row.text(
            ui,
            m.title.as_str(),
            theme::heading2_style(),
            vec2(10.0, 5.0),
            state_width,
        );
        let detail = RichText::new(format!(
            "{}　·　{} 回　·　{}",
            m.owner,
            format::count(m.downloads_count),
            m.summary.replace('\n', " ")
        ))
        .color(row.weak_color());
        row.text(ui, detail, TextStyle::Small, vec2(10.0, 27.0), 0.0);
        row.response.clicked()
    }

    fn installed_version(&self, name: &str) -> Option<Version> {
        self.mods.as_ref().ok()?.version_of(name)
    }

    /// 選んだ Mod の詳細。「追加」「更新」が押されたら、その名前を返す。
    fn portal_details(
        &mut self,
        ui: &mut Ui,
        view: &mut PortalView,
        height: f32,
    ) -> Option<String> {
        let name = view.selected.clone()?;
        self.load_details(view, &name);
        let details = match view.details.get(&name) {
            Some(Some(Ok(details))) => Arc::clone(details),
            Some(Some(Err(e))) => {
                ui.colored_label(color::ERROR, e);
                return None;
            }
            _ => {
                widgets::paint_spinner(ui, ui.max_rect());
                return None;
            }
        };
        let factorio = self.factorio_version()?;
        let release = details.latest_for(factorio);

        ui.horizontal_top(|ui| {
            let (rect, _) =
                ui.allocate_exact_size(vec2(THUMBNAIL_SIZE, THUMBNAIL_SIZE), Sense::hover());
            let path = details.thumbnail.as_deref();
            let image = path.map(|path| self.images.mod_thumbnail(path));
            let loading = matches!(image, Some(None));
            match image.flatten().and_then(|loaded| loaded.texture) {
                Some(texture) => widgets::paint_image_cover(ui, &texture, rect),
                None => widgets::paint_image_placeholder(ui, rect, loading),
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                heading(ui, &details.title);
                ui.label(weak(&details.owner));
                if let Some(release) = release {
                    ui.label(format!("バージョン {}", release.version));
                    let day = format::local_datetime(release.released_at);
                    ui.label(weak(format!("{} 更新", &day[..10])).small());
                }
                ui.label(weak(format!("{} 回", format::count(details.downloads_count))).small());
            });
        });
        ui.add_space(6.0);

        let dependencies = release.map(|r| r.dependencies()).unwrap_or_default();
        ScrollArea::vertical()
            .id_salt(&name)
            .max_height((height - THUMBNAIL_SIZE - 6.0 - 64.0).max(60.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(Label::new(&details.summary).wrap());
                for (label, kinds) in [
                    (
                        "必要な Mod",
                        &[DependencyKind::Required, DependencyKind::RequiredNoOrder][..],
                    ),
                    ("おすすめの Mod", &[DependencyKind::Recommended][..]),
                    ("任意の Mod", &[DependencyKind::Optional][..]),
                    ("一緒に使えない Mod", &[DependencyKind::Incompatible][..]),
                ] {
                    let names: Vec<&str> = dependencies
                        .iter()
                        .filter(|d| kinds.contains(&d.kind) && d.name != "base")
                        .map(|d| d.name.as_str())
                        .collect();
                    if !names.is_empty() {
                        ui.add_space(6.0);
                        ui.label(weak(label).small());
                        ui.add(Label::new(names.join("、")).wrap());
                    }
                }
            });

        let mut install = false;
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                let web = FButton::icon(Icon::External, "Mod Portal で開く");
                if ui.add(web.min_size(Vec2::splat(32.0))).clicked() {
                    self.open_url(Portal::web_url(&name));
                }
                let installed = self.installed_version(&name);
                let running = self.selected.as_ref().is_some_and(|id| self.is_running(id));
                let (label, enabled) = match (release, installed) {
                    (None, _) => ("未対応".to_owned(), false),
                    (Some(r), Some(v)) if v >= r.version => (format!("導入済み（{v}）"), false),
                    (Some(r), Some(v)) => (format!("更新（{v} → {}）", r.version), true),
                    (Some(_), None) => ("追加".to_owned(), true),
                };
                let button = FButton::confirm(label).min_size(vec2(ui.available_width(), 32.0));
                install = ui.add_enabled(enabled && !running, button).clicked();
            });
        });
        install.then_some(name)
    }
}

impl PortalView {
    /// 条件が変わっていれば検索し直す。
    fn search(&mut self, catalog: &Catalog) {
        let key = (self.query.clone(), self.category, self.sort);
        if self.searched.as_ref() != Some(&key) {
            self.hits = catalog.search(&self.query, self.category, self.sort);
            self.searched = Some(key);
        }
    }
}
