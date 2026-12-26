//! A new version installed over the running app (`brew upgrade`) opens in its place: the app
//! notices its bundle now holds another version, quits, and leaves a helper that opens the new
//! one once this process is gone. Homebrew can't do it itself: cask install steps run
//! sandboxed, with no Apple Events or `open`. As gitviber, claudex and nook do.

use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::AppHandle;

/// The running bundle's Info.plist, for an app run from a `.app` (not `tauri dev`).
fn info_plist() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let contents = exe.parent()?.parent()?;
    let bundle = contents.parent()?;
    (bundle.extension()? == "app").then(|| contents.join("Info.plist"))
}

/// CFBundleShortVersionString of an XML Info.plist, as Tauri writes it.
fn version_in(plist: &str) -> Option<&str> {
    let after = &plist[plist.find("<key>CFBundleShortVersionString</key>")?..];
    let start = after.find("<string>")? + "<string>".len();
    let len = after[start..].find("</string>")?;
    Some(after[start..start + len].trim()).filter(|v| !v.is_empty())
}

/// The version installed at `plist` now, when it's another than this one's. None while the file
/// is missing or half-written, as it is for a moment while the upgrade swaps the bundle.
fn installed_other(plist: &Path) -> Option<String> {
    let text = std::fs::read_to_string(plist).ok()?;
    let v = version_in(&text)?;
    (v != env!("CARGO_PKG_VERSION")).then(|| v.to_string())
}

/// Checks the bundle every few seconds: one small file read.
pub async fn watch(app: AppHandle) {
    let Some(plist) = info_plist() else { return };
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let Some(version) = installed_other(&plist) else {
            continue;
        };
        // Homebrew moves the bundle in whole, but give the move a moment.
        tokio::time::sleep(Duration::from_secs(1)).await;
        if installed_other(&plist).as_deref() != Some(&version) {
            continue;
        }
        tracing::info!("version {version} installed: reopening into it");
        reopen_after_exit();
        app.exit(0);
        return;
    }
}

/// A detached helper opens the app once this process is gone: `open` before then would only
/// raise the dying one.
fn reopen_after_exit() {
    let pid = std::process::id().to_string();
    let _ = std::process::Command::new("/bin/sh")
        .args([
            "-c",
            "i=0; while kill -0 \"$1\" 2>/dev/null && [ \"$i\" -lt 100 ]; do sleep 0.1; i=$((i+1)); done; \
             exec /usr/bin/open -g -b dev.t3fleet.app",
            "sh",
            &pid,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_tauris_plist() {
        let plist = "<?xml version=\"1.0\"?>\n<plist version=\"1.0\"><dict>\n\
            <key>CFBundleShortVersionString</key>\n<string>0.3.3</string>\n</dict></plist>";
        assert_eq!(version_in(plist), Some("0.3.3"));
        assert_eq!(version_in("<plist><dict></dict></plist>"), None);
        assert_eq!(
            version_in("<key>CFBundleShortVersionString</key><string></string>"),
            None
        );
    }

    #[test]
    fn only_another_version_counts() {
        let dir = std::env::temp_dir().join(format!("t3fleet-relaunch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plist = dir.join("Info.plist");
        assert_eq!(
            installed_other(&plist),
            None,
            "missing while the bundle is swapped"
        );
        let write = |v: &str| {
            std::fs::write(
                &plist,
                format!("<key>CFBundleShortVersionString</key><string>{v}</string>"),
            )
            .unwrap()
        };
        write(env!("CARGO_PKG_VERSION"));
        assert_eq!(installed_other(&plist), None);
        write("99.0.0");
        assert_eq!(installed_other(&plist).as_deref(), Some("99.0.0"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
