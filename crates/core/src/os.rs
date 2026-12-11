//! OS の機能を呼ぶ小物。

use std::{path::Path, process::Command};

use crate::{Result, error::IoResultExt};

/// フォルダをエクスプローラー（Finder など）で開く。
pub fn open_folder(path: &Path) -> Result<()> {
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
