//! Update notices: Mandor checks the newest GitHub Release for a newer version and, on
//! the user's word, downloads and installs it.
//!
//! The release workflow (`.github/workflows/app-release.yml`) uploads `latest.json` and
//! the signed setup program to every release. The app reads
//! `releases/latest/download/latest.json` (see `plugins > updater` in `tauri.conf.json`),
//! and the updater plugin refuses any setup program that is not signed with the private
//! key that matches the public key built into the app. On Windows the plugin runs the
//! new setup program in passive mode (a progress bar, no questions) with `/UPDATE`, which
//! keeps the Start menu and desktop shortcuts as they are, and the setup program starts
//! Mandor again when it is done.
//!
//! The check is off when the app has no public key yet (`pubkey` is empty) and in debug
//! builds, so a missing key never shows an error.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use mandor_core::tr;

use crate::AppState;

/// Download progress of an update, for the window: `{ downloaded, total }` in bytes.
pub(crate) const EVENT_UPDATE_PROGRESS: &str = "mandor://update-progress";

/// The update found by the last check, kept so that "Update now" installs exactly
/// the version the window showed.
#[derive(Default)]
pub(crate) struct PendingUpdate(Mutex<Option<Update>>);

/// What a check found.
#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum UpdateCheck {
    /// Update checks are off in this build; `reason` says why.
    Off { reason: String },
    /// This is the newest version.
    UpToDate { current: String },
    /// A newer version is out.
    Available {
        current: String,
        version: String,
        /// The release notes in `latest.json`, if any.
        notes: Option<String>,
        /// When the release was published (RFC 3339), if known.
        date: Option<String>,
    },
    /// The check did not get an answer (no internet, GitHub down, a release without
    /// `latest.json`). The window stays quiet about this unless the user asked.
    Failed { message: String },
}

#[derive(Clone, Debug, Serialize)]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

/// Why update checks are off in this build, if they are.
fn off_reason(app: &AppHandle) -> Option<String> {
    if cfg!(debug_assertions) {
        return Some(tr!(
            "Update checks are off in development builds.",
            "Cek update mati di versi pengembangan."
        ));
    }
    let pubkey = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .unwrap_or_default();
    if pubkey.trim().is_empty() {
        return Some(tr!(
            "This version has no update key yet, so Mandor does not check for updates.",
            "Versi ini belum punya kunci update, jadi Mandor tidak mengecek update."
        ));
    }
    None
}

// GitHub may still point at a legacy 0.2–0.4 release. The plugin has already
// parsed and normalized the remote SemVer; accept only a plain, newer 0.1 patch.
fn newer_patch(current_patch: u64, version: &str) -> bool {
    version
        .strip_prefix("0.1.")
        .and_then(|patch| patch.parse::<u16>().ok())
        .is_some_and(|patch| u64::from(patch) > current_patch)
}

/// Checks the newest GitHub Release for a newer Mandor patch.
#[tauri::command]
pub(crate) async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<UpdateCheck, String> {
    let current = app.package_info().version.to_string();
    if let Some(reason) = off_reason(&app) {
        return Ok(UpdateCheck::Off { reason });
    }
    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            return Ok(UpdateCheck::Failed {
                message: e.to_string(),
            });
        }
    };
    let found = match updater.check().await {
        Ok(found) => found.filter(|u| newer_patch(app.package_info().version.patch, &u.version)),
        Err(e) => {
            return Ok(UpdateCheck::Failed {
                message: tr!(
                    "Cannot check for updates: {e}",
                    "Tidak bisa mengecek update: {e}"
                ),
            });
        }
    };
    let result = match &found {
        None => UpdateCheck::UpToDate { current },
        Some(u) => UpdateCheck::Available {
            current,
            version: u.version.clone(),
            notes: u.body.clone().filter(|b| !b.trim().is_empty()),
            date: u
                .raw_json
                .get("pub_date")
                .and_then(|d| d.as_str())
                .map(str::to_string),
        },
    };
    *pending.0.lock().unwrap_or_else(|e| e.into_inner()) = found;
    Ok(result)
}

/// Downloads the update found by the last check, checks its signature and installs it.
/// On Windows the setup program takes over and starts Mandor again; elsewhere the app
/// restarts itself.
#[tauri::command]
pub(crate) async fn update_install(
    app: AppHandle,
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
) -> Result<(), String> {
    // Installing closes Mandor, and closing must not kill workers mid-task.
    let active = state.engine.active();
    if active > 0 {
        return Err(busy_error(active));
    }
    if state.terms.window_live() > 0 {
        return Err(window_terminal_error());
    }
    let update = pending
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| {
            tr!(
                "No update is waiting. Check for updates again.",
                "Tidak ada update yang menunggu. Cek update lagi."
            )
        })?;

    let mut downloaded: u64 = 0;
    let progress_app = app.clone();
    let bytes = update
        .download(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = progress_app.emit(EVENT_UPDATE_PROGRESS, Progress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| tr!("Update failed: {e}", "Update gagal: {e}"))?;

    // A task or a terminal may have started during the download; the installer would
    // close it.
    {
        // No terminal starts between the check and the flag.
        let _opening = state.terms.opening.lock().await;
        state.engine.set_closing(true);
        let active = state.engine.active();
        if active > 0 {
            state.engine.set_closing(false);
            return Err(busy_error(active));
        }
        if state.terms.window_live() > 0 {
            state.engine.set_closing(false);
            return Err(window_terminal_error());
        }
    }
    if let Err(e) = update.install(bytes) {
        state.engine.set_closing(false);
        return Err(tr!("Update failed: {e}", "Update gagal: {e}"));
    }

    // Windows never gets here: the setup program takes over.
    app.restart()
}

pub(crate) fn window_terminal_error() -> String {
    tr!(
        "A terminal is open that ends with Mandor. Close it first, then update.",
        "Ada terminal yang berakhir bersama Mandor. Tutup dulu, lalu perbarui."
    )
}

pub(crate) fn busy_error(active: usize) -> String {
    let tasks = if active == 1 { "task is" } else { "tasks are" };
    tr!(
        "{active} {tasks} still running or queued. Wait or cancel first, then update.",
        "{active} tugas masih berjalan atau antre. Tunggu selesai atau hentikan dulu, lalu update."
    )
}

#[cfg(test)]
mod tests {
    use super::newer_patch;

    #[test]
    fn offers_only_newer_stable_patches() {
        assert!(newer_patch(1, "0.1.2"));
        assert!(newer_patch(9, "0.1.10"));
        for version in [
            "0.1.0",
            "0.1.1",
            "0.1.2-rc.1",
            "0.1.2+build",
            "0.2.0",
            "0.3.1",
            "0.4.0",
            "0.10.2",
            "1.1.2",
        ] {
            assert!(!newer_patch(1, version), "{version}");
        }
    }
}
