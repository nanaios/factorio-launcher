//! プロファイル（Mod 構成・セーブ・Mod 設定をまとめた単位）の作成・一覧・複製・削除。
//!
//! 1 プロファイル = `profiles/<id>/` のフォルダ 1 つ。
//!
//! ```text
//! profiles/<id>/
//!   profile.toml   名前や作成日時（ProfileMeta）
//!   icon.png       アイコンにした画像（選んでいれば）
//!   mods/          Mod と mod-list.json・mod-settings.dat
//!   saves/
//!   config/        起動用の config.ini（起動のたびに [path] を書き直す）
//!   backups/       セーブのバックアップ
//! ```
//!
//! ほかに、既存の Factorio のデータ（`%APPDATA%\Factorio`）をそのまま使う**標準プロファイル**が 1 つある。
//! ランチャーが覚えておくもの（`profile.toml`・`icon.png`・`backups/`）だけを `profiles/_standard/` に置き、
//! Mod やセーブは元の場所のものを使う。

use std::{
    fs,
    path::{Path, PathBuf},
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Server, error::IoResultExt, fs_util, os};

/// プロファイル名の最大文字数。
pub const MAX_NAME_CHARS: usize = 64;

/// 標準プロファイルの ID。ほかのプロファイルの ID には使わない `_` を入れて、重ならないようにする。
pub const STANDARD_ID: &str = "_standard";

const STANDARD_NAME: &str = "標準の Factorio";

const META_FILE: &str = "profile.toml";
const ICON_FILE: &str = "icon.png";

/// 複製のときにコピーしないもの。Factorio が実行中に作る一時ファイルやログ。
const SKIP_ON_DUPLICATE: &[&str] = &[
    META_FILE,
    ".lock",
    "factorio-current.log",
    "factorio-previous.log",
    "temp",
    "backups",
];

const MODS_DIR: &str = "mods";

/// `profile.toml` の中身。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileMeta {
    pub name: String,
    pub created_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_played_at: Option<Timestamp>,
    /// 「マイブループリント」をほかのプロファイルと共有するか。
    #[serde(default = "default_true")]
    pub share_blueprints: bool,
    /// 登録した外部サーバー。追加した順
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,
}

fn default_true() -> bool {
    true
}

impl ProfileMeta {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            created_at: Timestamp::now(),
            last_played_at: None,
            share_blueprints: true,
            servers: Vec::new(),
        }
    }

    fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).at(path)?;
        toml::from_str(&text).map_err(|e| Error::Parse {
            path: path.to_owned(),
            message: e.message().to_owned(),
        })
    }
}

/// フォルダと結びついたプロファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// フォルダ名。プロファイルを指す ID として使う。
    pub id: String,
    /// Factorio が読み書きするフォルダ（write-data）
    pub dir: PathBuf,
    /// ランチャーが `profile.toml` とアイコンとバックアップを置くフォルダ。標準プロファイルのほかは `dir` と同じ
    pub launcher_dir: PathBuf,
    pub meta: ProfileMeta,
    /// アイコンにした画像の更新日時。画像を選んでいなければ `None`
    pub icon: Option<Timestamp>,
}

impl Profile {
    pub fn name(&self) -> &str {
        &self.meta.name
    }

    /// 既存の Factorio のデータをそのまま使う、標準プロファイルか。
    pub fn is_standard(&self) -> bool {
        self.id == STANDARD_ID
    }

    pub fn mods_dir(&self) -> PathBuf {
        self.dir.join(MODS_DIR)
    }

    pub fn saves_dir(&self) -> PathBuf {
        self.dir.join("saves")
    }

    pub fn config_dir(&self) -> PathBuf {
        self.dir.join("config")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.launcher_dir.join("backups")
    }

    /// アイコンにした画像。選んでいなければない。
    pub fn icon_file(&self) -> PathBuf {
        self.launcher_dir.join(ICON_FILE)
    }

    /// Factorio が書いたログ。一度も起動していなければない。
    pub fn log_file(&self) -> PathBuf {
        self.dir.join("factorio-current.log")
    }

    /// `saves/` の中のセーブを新しい順に並べる。
    pub fn saves(&self) -> Result<Vec<crate::SaveFile>> {
        crate::saves::list_saves(&self.saves_dir())
    }

    fn meta_file(&self) -> PathBuf {
        self.launcher_dir.join(META_FILE)
    }

    pub(crate) fn save_meta(&self) -> Result<()> {
        let path = self.meta_file();
        let text = toml::to_string_pretty(&self.meta).map_err(|e| Error::Parse {
            path: path.clone(),
            message: e.to_string(),
        })?;
        fs_util::write_atomic(&path, text.as_bytes())
    }

    fn load(dir: &Path) -> Result<Self> {
        let meta = ProfileMeta::load(&dir.join(META_FILE))?;
        Ok(Self {
            id: dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            dir: dir.to_owned(),
            launcher_dir: dir.to_owned(),
            meta,
            icon: icon_modified(dir),
        })
    }
}

/// [`ProfileStore::list`] の結果。
#[derive(Debug, Default)]
pub struct ProfileList {
    /// 標準プロファイル、続けて名前順に並べたほかのプロファイル。
    pub profiles: Vec<Profile>,
    /// `profile.toml` が壊れていて読めなかったもの。
    pub broken: Vec<Error>,
}

/// `profiles/` フォルダの中のプロファイルを扱う。
#[derive(Clone, Debug)]
pub struct ProfileStore {
    dir: PathBuf,
    /// 標準プロファイルの使う、既存の Factorio のデータフォルダ
    standard_dir: Option<PathBuf>,
}

impl ProfileStore {
    pub fn new(profiles_dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: profiles_dir.into(),
            standard_dir: None,
        }
    }

    /// 標準プロファイルの使うフォルダを決める。`None` なら標準プロファイルを出さない。
    pub fn set_standard_dir(&mut self, dir: Option<PathBuf>) {
        self.standard_dir = dir;
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 標準プロファイルを先頭に、ほかを名前順に並べる。`profile.toml` のないフォルダは無視する。
    pub fn list(&self) -> Result<ProfileList> {
        let mut list = ProfileList::default();
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => Some(entries),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e).at(&self.dir),
        };
        for entry in entries.into_iter().flatten() {
            let dir = entry.at(&self.dir)?.path();
            if !dir.join(META_FILE).is_file() || dir.ends_with(STANDARD_ID) {
                continue;
            }
            match Profile::load(&dir) {
                Ok(profile) => list.profiles.push(profile),
                Err(e) => list.broken.push(e),
            }
        }
        list.profiles.sort_by(|a, b| {
            a.meta
                .name
                .to_lowercase()
                .cmp(&b.meta.name.to_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        match self.standard() {
            Ok(standard) => list.profiles.splice(0..0, standard).for_each(drop),
            Err(e) => list.broken.push(e),
        }
        Ok(list)
    }

    /// 標準プロファイル。何かを覚えておくときまで、`profile.toml` は作らない。
    fn standard(&self) -> Result<Option<Profile>> {
        let Some(dir) = &self.standard_dir else {
            return Ok(None);
        };
        let launcher_dir = self.dir.join(STANDARD_ID);
        let meta_file = launcher_dir.join(META_FILE);
        let meta = if meta_file.is_file() {
            ProfileMeta::load(&meta_file)?
        } else {
            ProfileMeta::new(STANDARD_NAME)
        };
        Ok(Some(Profile {
            id: STANDARD_ID.to_owned(),
            dir: dir.clone(),
            icon: icon_modified(&launcher_dir),
            launcher_dir,
            meta,
        }))
    }

    pub fn get(&self, id: &str) -> Result<Profile> {
        if id == STANDARD_ID {
            return self
                .standard()?
                .ok_or_else(|| Error::ProfileNotFound(id.to_owned()));
        }
        let dir = self.dir.join(id);
        if !is_valid_id(id) || !dir.join(META_FILE).is_file() {
            return Err(Error::ProfileNotFound(id.to_owned()));
        }
        Profile::load(&dir)
    }

    /// 空のプロファイルを作る。
    pub fn create(&self, name: &str) -> Result<Profile> {
        let name = validate_name(name)?;
        let profile = self.reserve(&name)?;
        for dir in [profile.mods_dir(), profile.saves_dir()] {
            fs::create_dir_all(&dir).at(&dir)?;
        }
        profile.save_meta()?;
        Ok(profile)
    }

    /// Mod・セーブ・設定ごとコピーした新しいプロファイルを作る。
    ///
    /// 標準プロファイルには使えない。関係のないファイルまで入っているので、代わりに [`crate::import`] で
    /// 要るものだけを取り込む。
    pub fn duplicate(&self, source: &Profile, new_name: &str) -> Result<Profile> {
        if source.is_standard() {
            return Err(Error::StandardProfile);
        }
        let name = validate_name(new_name)?;
        let mut profile = self.reserve(&name)?;
        // Mod の zip は書き換わらないので、ハードリンクにして容量を食わないようにする
        let source_mods = source.mods_dir();
        let copied = fs_util::copy_dir_all(
            &source.dir,
            &profile.dir,
            &|entry| SKIP_ON_DUPLICATE.contains(&entry),
            &|from, to| {
                let is_mod_zip = from.parent() == Some(&source_mods)
                    && from
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
                if is_mod_zip {
                    fs_util::link_or_copy(from, to)
                } else {
                    fs_util::copy_file(from, to)
                }
            },
        );
        if let Err(e) = copied {
            // 途中まで作ったフォルダは残さない
            let _ = fs::remove_dir_all(&profile.dir);
            return Err(e);
        }
        profile.meta.share_blueprints = source.meta.share_blueprints;
        profile.meta.servers = source.meta.servers.clone();
        profile.icon = icon_modified(&profile.launcher_dir);
        profile.save_meta()?;
        Ok(profile)
    }

    /// ブループリントをほかのプロファイルと共有するかどうかを変える。次の起動から効く。
    pub fn set_share_blueprints(&self, profile: &mut Profile, share: bool) -> Result<()> {
        profile.meta.share_blueprints = share;
        profile.save_meta()
    }

    pub fn rename(&self, profile: &mut Profile, new_name: &str) -> Result<()> {
        profile.meta.name = validate_name(new_name)?;
        profile.save_meta()
    }

    /// アイコンの画像を変える。`png` は [`crate::icon::from_file`] で作ったもの。`None` なら画像を外す。
    pub fn set_icon(&self, profile: &mut Profile, png: Option<&[u8]>) -> Result<()> {
        let path = profile.icon_file();
        match png {
            Some(png) => fs_util::write_atomic(&path, png)?,
            None => fs_util::remove_file_if_exists(&path)?,
        }
        profile.icon = icon_modified(&profile.launcher_dir);
        Ok(())
    }

    /// プロファイルのフォルダを、中身（セーブも含む）ごとごみ箱に移す。
    pub fn move_to_trash(&self, profile: &Profile) -> Result<()> {
        self.check_deletable(profile)?;
        os::move_to_trash(&profile.dir)
    }

    /// [`ProfileStore::move_to_trash`] でごみ箱に移したものを戻す。
    pub fn restore_from_trash(&self, profile: &Profile) -> Result<()> {
        os::restore_from_trash(&profile.dir)
    }

    /// プロファイルのフォルダを中身ごと削除する。元に戻せない。
    pub fn delete(&self, profile: &Profile) -> Result<()> {
        self.check_deletable(profile)?;
        fs::remove_dir_all(&profile.dir).at(&profile.dir)
    }

    /// 消してよいフォルダか。標準プロファイルや、プロファイルではないフォルダは消さない。
    fn check_deletable(&self, profile: &Profile) -> Result<()> {
        if profile.is_standard() {
            return Err(Error::StandardProfile);
        }
        // 念のため、profiles/ の直下にある本物のプロファイルだけを消す
        let inside_store = profile.dir.parent() == Some(self.dir.as_path());
        if !inside_store || !is_valid_id(&profile.id) || !profile.meta_file().is_file() {
            return Err(Error::NotAProfileDir(profile.dir.clone()));
        }
        Ok(())
    }

    /// 名前から ID を決めてフォルダを作る（中身はまだ空）。
    fn reserve(&self, name: &str) -> Result<Profile> {
        fs::create_dir_all(&self.dir).at(&self.dir)?;
        let base = slugify(name);
        for n in 1u32.. {
            let id = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            let dir = self.dir.join(&id);
            match fs::create_dir(&dir) {
                Ok(()) => {
                    return Ok(Profile {
                        id,
                        launcher_dir: dir.clone(),
                        dir,
                        meta: ProfileMeta::new(name),
                        icon: None,
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).at(&dir),
            }
        }
        unreachable!("u32 を使い切るほどプロファイルは作れない")
    }
}

/// アイコンの画像の更新日時。なければ `None`。
fn icon_modified(launcher_dir: &Path) -> Option<Timestamp> {
    let metadata = fs::metadata(launcher_dir.join(ICON_FILE)).ok()?;
    Timestamp::try_from(metadata.modified().ok()?).ok()
}

/// 前後の空白を取り、空や長すぎる名前を弾く。
pub fn validate_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::EmptyProfileName);
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::ProfileNameTooLong {
            max: MAX_NAME_CHARS,
        });
    }
    Ok(name.to_owned())
}

/// 名前からフォルダ名を作る。ASCII の英数字だけを残し、ほかは `-` にする。
/// 英数字が残らない（日本語だけの名前など）ときは `profile`。
fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_matches('-').chars().take(40).collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "profile".to_owned()
    } else {
        slug.to_owned()
    }
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, ProfileStore) {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(tmp.path().join("profiles"));
        (tmp, store)
    }

    #[test]
    fn slugify_names() {
        assert_eq!(slugify("Krastorio 2"), "krastorio-2");
        assert_eq!(slugify("  Space Age + QoL!! "), "space-age-qol");
        assert_eq!(slugify("バニラ"), "profile");
        assert_eq!(slugify("Py 全部入り"), "py");
        assert!(slugify(&"a".repeat(100)).len() <= 40);
    }

    #[test]
    fn validate_names() {
        assert_eq!(validate_name("  バニラ ").unwrap(), "バニラ");
        assert!(matches!(validate_name("   "), Err(Error::EmptyProfileName)));
        assert!(validate_name(&"あ".repeat(MAX_NAME_CHARS)).is_ok());
        assert!(matches!(
            validate_name(&"あ".repeat(MAX_NAME_CHARS + 1)),
            Err(Error::ProfileNameTooLong { .. })
        ));
    }

    #[test]
    fn create_and_list() {
        let (_tmp, store) = store();
        assert!(store.list().unwrap().profiles.is_empty());

        let b = store.create("Krastorio 2").unwrap();
        let a = store.create("バニラ").unwrap();
        assert_eq!(b.id, "krastorio-2");
        assert_eq!(a.id, "profile");
        assert!(a.mods_dir().is_dir());
        assert!(a.saves_dir().is_dir());

        let list = store.list().unwrap();
        let names: Vec<_> = list.profiles.iter().map(Profile::name).collect();
        assert_eq!(names, ["Krastorio 2", "バニラ"]);
        assert!(list.broken.is_empty());
        assert_eq!(store.get("krastorio-2").unwrap(), b);
    }

    #[test]
    fn same_name_gets_unique_ids() {
        let (_tmp, store) = store();
        let ids: Vec<_> = (0..3)
            .map(|_| store.create("Vanilla").unwrap().id)
            .collect();
        assert_eq!(ids, ["vanilla", "vanilla-2", "vanilla-3"]);
    }

    #[test]
    fn duplicate_copies_contents_but_not_logs() {
        let (_tmp, store) = store();
        let mut source = store.create("Vanilla").unwrap();
        fs::write(source.saves_dir().join("my-base.zip"), b"save").unwrap();
        fs::write(source.dir.join("factorio-current.log"), b"log").unwrap();
        fs::create_dir_all(source.backups_dir()).unwrap();
        fs::write(source.mods_dir().join("flib_0.17.2.zip"), b"mod").unwrap();
        store.set_share_blueprints(&mut source, false).unwrap();

        let copy = store.duplicate(&source, "Vanilla のコピー").unwrap();
        assert_eq!(copy.id, "vanilla-2");
        assert_eq!(copy.name(), "Vanilla のコピー");
        assert!(!copy.meta.share_blueprints);
        assert!(!copy.backups_dir().exists());
        assert_eq!(
            fs::read(copy.mods_dir().join("flib_0.17.2.zip")).unwrap(),
            b"mod"
        );
        assert_eq!(
            fs::read(copy.saves_dir().join("my-base.zip")).unwrap(),
            b"save"
        );
        assert!(!copy.dir.join("factorio-current.log").exists());
        // 元のプロファイルはそのまま
        assert_eq!(store.get("vanilla").unwrap().name(), "Vanilla");
    }

    #[test]
    fn rename_keeps_id() {
        let (_tmp, store) = store();
        let mut profile = store.create("Vanilla").unwrap();
        store.rename(&mut profile, "Space Age").unwrap();
        let loaded = store.get("vanilla").unwrap();
        assert_eq!(loaded.name(), "Space Age");
        assert!(store.rename(&mut profile, " ").is_err());
    }

    #[test]
    fn icon_is_kept_with_the_profile() {
        let (_tmp, store) = store();
        let mut profile = store.create("Vanilla").unwrap();
        assert_eq!(profile.icon, None);
        store.set_icon(&mut profile, Some(b"one")).unwrap();
        assert!(profile.icon.is_some());
        assert_eq!(fs::read(profile.icon_file()).unwrap(), b"one");
        assert_eq!(store.get("vanilla").unwrap(), profile);

        // 複製にも付く。後から変えても、互いに影響しない
        let mut copy = store.duplicate(&profile, "Copy").unwrap();
        assert!(copy.icon.is_some());
        assert_eq!(store.get("copy").unwrap(), copy);
        store.set_icon(&mut copy, Some(b"two")).unwrap();
        assert_eq!(fs::read(profile.icon_file()).unwrap(), b"one");

        store.set_icon(&mut profile, None).unwrap();
        assert_eq!(profile.icon, None);
        assert!(!profile.icon_file().exists());
        assert_eq!(store.get("vanilla").unwrap(), profile);
        // 付いていないときに外しても、何も起きない
        store.set_icon(&mut profile, None).unwrap();
    }

    #[test]
    fn delete_removes_folder() {
        let (_tmp, store) = store();
        let profile = store.create("Vanilla").unwrap();
        fs::write(profile.saves_dir().join("a.zip"), b"save").unwrap();
        store.delete(&profile).unwrap();
        assert!(!profile.dir.exists());
        assert!(store.list().unwrap().profiles.is_empty());
    }

    #[test]
    fn delete_refuses_folders_outside_store() {
        let (tmp, store) = store();
        let outside = tmp.path().join("important");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join(META_FILE), "name = \"x\"").unwrap();
        let fake = Profile {
            id: "important".into(),
            dir: outside.clone(),
            launcher_dir: outside.clone(),
            meta: ProfileMeta::new("x"),
            icon: None,
        };
        assert!(matches!(store.delete(&fake), Err(Error::NotAProfileDir(_))));
        assert!(matches!(
            store.move_to_trash(&fake),
            Err(Error::NotAProfileDir(_))
        ));
        assert!(outside.exists());
    }

    #[test]
    fn broken_meta_is_reported() {
        let (_tmp, store) = store();
        store.create("Vanilla").unwrap();
        let broken = store.dir().join("broken");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join(META_FILE), "name = ").unwrap();
        // profile.toml がないフォルダは数えない
        fs::create_dir_all(store.dir().join("not-a-profile")).unwrap();

        let list = store.list().unwrap();
        assert_eq!(list.profiles.len(), 1);
        assert_eq!(list.broken.len(), 1);
    }

    #[test]
    fn standard_profile_uses_main_data_in_place() {
        let (tmp, mut store) = store();
        assert!(
            store.get(STANDARD_ID).is_err(),
            "場所が決まるまでは出さない"
        );
        let main = tmp.path().join("Factorio");
        store.set_standard_dir(Some(main.clone()));
        // プロファイルのフォルダがまだなくても出る
        assert_eq!(store.list().unwrap().profiles.len(), 1);
        store.create("A").unwrap();
        // 似た名前を付けても ID は重ならない
        assert_eq!(store.create("_standard").unwrap().id, "standard");

        let mut standard = store.list().unwrap().profiles.remove(0);
        assert!(standard.is_standard());
        assert_eq!(standard.name(), STANDARD_NAME);
        assert_eq!(standard.saves_dir(), main.join("saves"));
        assert!(!store.dir().join(STANDARD_ID).exists(), "まだ何も書かない");

        // ランチャーが覚えておくものは、Factorio のフォルダには書かない
        store.set_icon(&mut standard, Some(b"icon")).unwrap();
        assert!(store.get(STANDARD_ID).unwrap().icon.is_some());
        store.rename(&mut standard, "いつもの").unwrap();
        assert!(!main.exists());
        assert!(standard.backups_dir().starts_with(store.dir()));
        let list = store.list().unwrap();
        let names: Vec<_> = list.profiles.iter().map(Profile::name).collect();
        assert_eq!(names, ["いつもの", "_standard", "A"]);
        assert_eq!(store.get(STANDARD_ID).unwrap(), standard);

        fs::create_dir_all(standard.saves_dir()).unwrap();
        assert!(matches!(
            store.delete(&standard),
            Err(Error::StandardProfile)
        ));
        assert!(matches!(
            store.move_to_trash(&standard),
            Err(Error::StandardProfile)
        ));
        assert!(matches!(
            store.duplicate(&standard, "Copy"),
            Err(Error::StandardProfile)
        ));
        assert!(standard.saves_dir().is_dir());
        assert_eq!(store.list().unwrap().profiles.len(), 3);
    }

    #[test]
    fn get_rejects_path_like_ids() {
        let (_tmp, store) = store();
        store.create("Vanilla").unwrap();
        assert!(store.get("../profiles/vanilla").is_err());
        assert!(store.get("missing").is_err());
    }
}
