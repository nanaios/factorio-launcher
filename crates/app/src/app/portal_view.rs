//! Mod Portal から Mod を探す画面。

use std::{collections::HashMap, sync::Arc, time::Duration};

use eframe::egui::{
    self, Align, Label, Layout, Response, RichText, ScrollArea, Sense, TextStyle, Ui, Vec2, vec2,
};
use factorio_launcher_core::{
    Version, format,
    portal::{Catalog, CatalogMod, ModDetails, Portal, SortBy},
};

use super::{
    BOTTOM_BUTTON_HEIGHT, LauncherApp, back_button, bottom_panel, center_panel, fill_with_stripes,
    top_panel,
};
use crate::{
    icons::{self, Icon},
    jobs::Job,
    skin::Backdrop,
    theme::{self, color},
    widgets::{self, FButton, deep_panel, dropdown, heading, list_row, search_field, weak},
};

const ROW_HEIGHT: f32 = 50.0;
const DETAIL_WIDTH: f32 = 340.0;
const THUMBNAIL_SIZE: f32 = 96.0;

/// 一覧のキャッシュを使い続ける時間。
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

    /// Mod を探す画面。左に検索結果、右に選んだものの詳細を並べる。
    pub(super) fn portal_screen(&mut self, ui: &mut Ui) {
        // 状態を取り出して描き、戻るのでなければ戻す
        let Some(mut view) = self.portal_view.take() else {
            return;
        };
        let mut back = false;
        let mut log_in = false;
        let mut reload = false;
        let mut install = None;
        top_panel(ui, |ui| {
            widgets::title_bar(ui, true, |ui| widgets::title(ui, "Mod を探す"), |_| {});
        });
        bottom_panel(ui, |ui| {
            ui.horizontal(|ui| {
                back = back_button(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    install = self.install_button(ui, &view);
                    self.status_rect = fill_with_stripes(ui);
                });
            });
        });
        center_panel(ui, |ui| {
            log_in = self.portal_toolbar(ui, &mut view);
            ui.add_space(8.0);
            let size = vec2(ui.available_width(), ui.available_height());
            let [mut left, mut right] = widgets::split(ui, size, DETAIL_WIDTH, 12.0);
            reload = self.portal_list(&mut left, &mut view, size.y);
            widgets::shallow_panel(&mut right, 12, |ui| {
                ui.set_min_size(ui.available_size());
                self.portal_details(ui, &mut view);
            });
        });

        if log_in {
            return self.play_to_log_in();
        }
        if back {
            return;
        }
        self.portal_view = Some(view);
        if reload {
            self.load_catalog(Duration::ZERO);
        }
        if let Some(name) = install
            && let Some(profile) = self.selected_profile().cloned()
        {
            self.install_from_portal(profile, vec![name]);
        }
    }

    /// 検索の欄と絞り込み。「Factorio でログイン」が押されたら `true`。
    fn portal_toolbar(&self, ui: &mut Ui, view: &mut PortalView) -> bool {
        ui.horizontal(|ui| {
            let edit = search_field(ui, &mut view.query, "Mod の検索", 260.0);
            if !view.focused {
                edit.request_focus();
                view.focused = true;
            }
            dropdown(ui, &mut view.category, &CATEGORIES);
            dropdown(ui, &mut view.sort, &SORTS);
            if view.logged_in {
                return false;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let log_in = self.login_button(ui);
                ui.colored_label(color::WARNING, "未ログイン");
                log_in
            })
            .inner
        })
        .inner
    }

    /// 検索結果の一覧。読み込めなかったときの「再読み込み」が押されたら `true`。
    fn portal_list(&mut self, ui: &mut Ui, view: &mut PortalView, height: f32) -> bool {
        let catalog = self.catalog.clone();
        if let Some(catalog) = &catalog {
            view.search(catalog);
        }
        deep_panel(ui, Backdrop::Frame, 0, |ui| {
            ui.set_min_size(vec2(ui.available_width(), height));
            let Some(catalog) = catalog else {
                let Some(error) = view.catalog_error.clone() else {
                    widgets::paint_spinner(ui, ui.max_rect());
                    return false;
                };
                ui.add_space(height * 0.4);
                return ui
                    .vertical_centered(|ui| {
                        ui.colored_label(color::ERROR, error);
                        let reload = ui.add(FButton::new("再読み込み")).clicked();
                        if reload {
                            view.catalog_error = None;
                        }
                        reload
                    })
                    .inner;
            };
            if view.hits.is_empty() {
                widgets::paint_empty(ui, ui.max_rect(), Icon::Search);
                return false;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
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
                        let row = self.portal_row(ui, m, selected);
                        if row.clicked() || row.secondary_clicked() {
                            view.selected = Some(m.name.clone());
                        }
                        widgets::context_menu(&row, |ui| {
                            if widgets::menu_item(ui, true, "Mod Portal で開く") {
                                self.open_url(Portal::web_url(&m.name));
                            }
                        });
                    }
                });
            view.hits = hits;
            false
        })
        .inner
    }

    /// 1 行。名前と、ひとことの説明。
    fn portal_row(&self, ui: &mut Ui, m: &CatalogMod, selected: bool) -> Response {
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
            let center = row.rect.right_center() - vec2(18.0, 0.0);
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
        let summary = RichText::new(m.summary.replace('\n', " ")).color(row.weak_color());
        let offset = vec2(10.0, 27.0);
        row.text(ui, summary, TextStyle::Small, offset, state_width);
        row.response
    }

    fn installed_version(&self, name: &str) -> Option<Version> {
        self.mods.as_ref().ok()?.version_of(name)
    }

    /// 選んだ Mod の詳細。一緒に入るものや併用できないものは、入れるときの確認で見せる。
    fn portal_details(&mut self, ui: &mut Ui, view: &mut PortalView) {
        let Some(name) = view.selected.clone() else {
            return;
        };
        self.load_details(view, &name);
        let details = match view.details.get(&name) {
            Some(Some(Ok(details))) => Arc::clone(details),
            Some(Some(Err(e))) => {
                ui.colored_label(color::ERROR, e);
                return;
            }
            _ => return widgets::paint_spinner(ui, ui.max_rect()),
        };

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
                let downloads = format::count(details.downloads_count);
                ui.label(weak(format!("{downloads} 回")).small());
            });
        });
        ui.add_space(6.0);
        ScrollArea::vertical()
            .id_salt(&name)
            .auto_shrink([false, true])
            .show(ui, |ui| ui.add(Label::new(&details.summary).wrap()));
    }

    /// 選んだ Mod を入れるボタン。押されたら、その名前を返す。
    fn install_button(&self, ui: &mut Ui, view: &PortalView) -> Option<String> {
        let name = view.selected.as_ref();
        let details = name.and_then(|name| view.details.get(name));
        let release = match details {
            Some(Some(Ok(details))) => self.factorio_version().map(|v| details.latest_for(v)),
            _ => None,
        };
        let installed = name.and_then(|name| self.installed_version(name));
        let running = self.selected.as_ref().is_some_and(|id| self.is_running(id));
        let (label, enabled) = match (release, installed) {
            // 選んでいないか、まだ読み込んでいる
            (None, _) => ("追加", false),
            (Some(None), _) => ("未対応", false),
            (Some(Some(release)), Some(installed)) if installed >= release.version => {
                ("導入済み", false)
            }
            (Some(Some(_)), Some(_)) => ("更新", true),
            (Some(Some(_)), None) => ("追加", true),
        };
        let button = FButton::confirm(label)
            .forward()
            .large()
            .min_size(vec2(220.0, BOTTOM_BUTTON_HEIGHT));
        let clicked = ui.add_enabled(enabled && !running, button).clicked();
        name.filter(|_| clicked).cloned()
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
