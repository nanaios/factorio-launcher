//! OS の機能を呼ぶ小物。

use std::{path::Path, process::Command};

use crate::{Error, Result, error::IoResultExt};

/// フォルダをエクスプローラー（Finder など）で開く。ファイルなら、関連付けられたアプリで開く。
pub fn open(path: &Path) -> Result<()> {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let program = "xdg-open";

    // explorer.exe は成功しても終了コード 1 を返すことがあるので、起動できたかだけを見る
    Command::new(program).arg(path).spawn().at(path)?;
    Ok(())
}

/// ごみ箱に移す。ごみ箱が使えない場所にあるときは、消さずにエラーにする。
pub(crate) fn move_to_trash(path: &Path) -> Result<()> {
    trash::delete(path).map_err(|e| Error::Trash {
        path: path.to_owned(),
        message: e.to_string(),
    })
}

/// [`move_to_trash`] でごみ箱に移したものを、元の場所に戻す。ごみ箱の中を探すので、時間がかかることがある。
pub(crate) fn restore_from_trash(path: &Path) -> Result<()> {
    let restored = find_and_restore(path).and_then(|()| {
        // 戻せなかったものがあっても、成功として返ってくることがある
        if path.exists() {
            Ok(())
        } else {
            Err("元の場所に戻せませんでした".to_owned())
        }
    });
    restored.map_err(|message| Error::Restore {
        path: path.to_owned(),
        message,
    })
}

#[cfg(not(target_os = "macos"))]
fn find_and_restore(path: &Path) -> Result<(), String> {
    use trash::os_limited;

    // ごみ箱には、シンボリックリンクなどをたどった後の場所が記録されている
    let parent = path.parent().and_then(|p| p.canonicalize().ok());
    let item = os_limited::list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|item| {
            Some(item.name.as_os_str()) == path.file_name()
                && item.original_parent.canonicalize().ok() == parent
        })
        .max_by_key(|item| item.time_deleted)
        .ok_or("ごみ箱に見つかりません")?;
    os_limited::restore_all([item]).map_err(|e| e.to_string())
}

/// macOS では、ごみ箱の中を調べる方法がない。
#[cfg(target_os = "macos")]
fn find_and_restore(_path: &Path) -> Result<(), String> {
    Err("ごみ箱を開いて戻してください".to_owned())
}
