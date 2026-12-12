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

/// ごみ箱に移す。
pub(crate) fn move_to_trash(path: &Path) -> Result<()> {
    trash::delete(path).map_err(|e| Error::Trash {
        path: path.to_owned(),
        message: e.to_string(),
    })
}
