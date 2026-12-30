//! A small box over any program: a shortcut opens it, one writes a task, and it goes. Off until
//! the user picks a shortcut. The box starts nothing itself: it hands what was written to the main
//! window, which sends it as if it was typed there, with the same rules and the same queue.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mandor_core::tr;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window,
};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcut, GlobalShortcutExt, ShortcutState};

pub(crate) const LABEL: &str = "quick";

/// The shortcuts to choose from. None of them types a letter or belongs to Windows.
pub(crate) const KEYS: [&str; 3] = ["Ctrl+Alt+M", "Ctrl+Alt+J", "Ctrl+Shift+Space"];

const WIDTH: f64 = 600.0;
/// Until the page says how high it is.
const HEIGHT: f64 = 104.0;
const MIN_HEIGHT: f64 = 60.0;
const MAX_HEIGHT: f64 = 480.0;

fn known(key: &str) -> bool {
    KEYS.contains(&key)
}

/// Whether the shortcut of the settings works: another program may own it.
pub(crate) fn works(app: &AppHandle, key: &str) -> bool {
    app.try_state::<GlobalShortcut<tauri::Wry>>()
        .is_some_and(|s| s.is_registered(key))
}

/// Takes the shortcut `new` into use in the place of `old`. When that fails, `old` stays.
pub(crate) fn change(app: &AppHandle, old: Option<&str>, new: Option<&str>) -> Result<(), String> {
    if let Some(key) = new {
        if !known(key) {
            return Err(tr(
                "This shortcut cannot be used",
                "Tombol pintas ini tidak bisa dipakai",
            )
            .into());
        }
        if !works(app, key) {
            // Loaded only now: who does not use it has nothing of it in the app.
            if app.try_state::<GlobalShortcut<tauri::Wry>>().is_none() {
                app.plugin(Builder::new().build())
                    .map_err(|e| e.to_string())?;
            }
            app.global_shortcut()
                .on_shortcut(key, |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle(app);
                    }
                })
                .map_err(|_| {
                    tr!(
                        "Another program already uses {key}. Choose another shortcut",
                        "{key} sudah dipakai program lain. Pilih tombol pintas lain"
                    )
                })?;
        }
    }
    if let Some(key) = old
        && Some(key) != new
        && works(app, key)
    {
        let _ = app.global_shortcut().unregister(key);
    }
    if new.is_none()
        && let Some(window) = app.get_webview_window(LABEL)
    {
        let _ = window.destroy();
    }
    Ok(())
}

/// Packs `(generation << 1) | focused` so pending blur timers never hide a reopened window.
struct FocusGate(AtomicU64);

impl FocusGate {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    fn transition(&self, focused: bool) -> u64 {
        let mut cur = self.0.load(Ordering::Relaxed);
        loop {
            let next_gen = (cur >> 1).wrapping_add(1);
            let next = (next_gen << 1) | u64::from(focused);
            match self.0.compare_exchange_weak(
                cur,
                next,
                Ordering::SeqCst,
                Ordering::Relaxed,
            ) {
                Ok(_) => return next_gen,
                Err(actual) => cur = actual,
            }
        }
    }

    fn should_hide(&self, token: u64) -> bool {
        let cur = self.0.load(Ordering::SeqCst);
        (cur >> 1) == token && (cur & 1) == 0
    }
}

/// Whether the box or the page in it has the focus, by the newest event of either.
static FOCUS: FocusGate = FocusGate::new();

/// It is there for one thing: who goes on elsewhere does not need it. What was written stays.
pub(crate) fn focus(window: &Window, has: bool) {
    let token = FOCUS.transition(has);
    if has {
        return;
    }
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        // On Windows the focus also goes from the window to its page, and some systems take it
        // away while the shortcut is down. That is over in a moment.
        tokio::time::sleep(Duration::from_millis(120)).await;
        if FOCUS.should_hide(token) {
            let _ = window.hide();
        }
    });
}

/// Opens the box, or puts it away when it shows.
fn toggle(app: &AppHandle) {
    let app = app.clone();
    // Not here: a window that is made while Windows waits for this answer never appears.
    tauri::async_runtime::spawn(async move {
        let window = match app.get_webview_window(LABEL) {
            Some(w) if w.is_visible().unwrap_or(false) => {
                FOCUS.transition(false);
                let _ = w.hide();
                return;
            }
            Some(w) => w,
            None => match create(&app) {
                Ok(w) => w,
                Err(e) => {
                    tracing::warn!("the quick task box could not open: {e}");
                    return;
                }
            },
        };
        place(&app, &window);
        FOCUS.transition(true);
        let _ = window.show();
        let _ = window.set_focus();
    });
}

fn create(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title(tr("Quick task", "Tugas cepat"))
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(WIDTH, MIN_HEIGHT)
        // GTK gives a window that cannot be resized at least 200 px, and this one has no edge to drag.
        .resizable(!cfg!(windows))
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .theme(Some(tauri::Theme::Dark))
        .background_color(tauri::window::Color(0x1c, 0x1c, 0x1e, 0xff))
        .build()
}

#[derive(Debug, Clone, Copy)]
struct ScreenRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
}

fn target_position(cursor: (f64, f64), screens: &[ScreenRect]) -> Option<(f64, f64)> {
    let screen = screens
        .iter()
        .find(|m| {
            let inside = |v: f64, from: i32, size: u32| {
                v >= f64::from(from) && v < f64::from(from) + f64::from(size)
            };
            inside(cursor.0, m.x, m.width) && inside(cursor.1, m.y, m.height)
        })
        .or(screens.first())?;
    let scale = if screen.scale.is_finite() && screen.scale > 0.0 {
        screen.scale
    } else {
        1.0
    };
    let from_x = f64::from(screen.x) / scale;
    let from_y = f64::from(screen.y) / scale;
    let width = f64::from(screen.width) / scale;
    let height = f64::from(screen.height) / scale;
    Some((from_x + (width - WIDTH) / 2.0, from_y + height * 0.22))
}

fn clamp_height(height: f64) -> Option<f64> {
    height.is_finite().then(|| height.clamp(MIN_HEIGHT, MAX_HEIGHT))
}

/// In the upper part of the screen that has the pointer.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let Ok(at) = app.cursor_position() else {
        return;
    };
    let screens: Vec<ScreenRect> = app
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            ScreenRect {
                x: p.x,
                y: p.y,
                width: s.width,
                height: s.height,
                scale: m.scale_factor(),
            }
        })
        .collect();
    if let Some((x, y)) = target_position((at.x, at.y), &screens) {
        let _ = window.set_position(LogicalPosition::new(x, y));
    }
}

/// The page is as high as what stands in it.
#[tauri::command]
pub(crate) fn quick_height(app: AppHandle, height: f64) {
    if let Some(window) = app.get_webview_window(LABEL)
        && let Some(clamped) = clamp_height(height)
    {
        let _ = window.set_size(LogicalSize::new(WIDTH, clamped));
    }
}

#[tauri::command]
pub(crate) fn quick_hide(app: AppHandle) {
    FOCUS.transition(false);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

/// Puts the box away and brings the main window to the front.
#[tauri::command]
pub(crate) fn quick_to_main(app: AppHandle) {
    quick_hide(app.clone());
    crate::show_main_window(&app);
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct QuickKeys {
    keys: [&'static str; 3],
    /// Whether the one of the settings works right now.
    works: bool,
}

#[tauri::command]
pub(crate) fn quick_keys(app: AppHandle, state: tauri::State<'_, crate::AppState>) -> QuickKeys {
    let key = state.config().settings.quick_task.clone();
    QuickKeys {
        keys: KEYS,
        works: key.is_some_and(|k| works(&app, &k)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_plugin_global_shortcut::Shortcut;

    #[test]
    fn every_shortcut_is_one_that_the_system_knows() {
        for key in KEYS {
            assert!(key.parse::<Shortcut>().is_ok(), "{key}");
        }
        assert!(!known("A"));
        assert!(!known(""));
    }

    #[test]
    fn focus_gate_invalidates_stale_blur_timers() {
        let gate = FocusGate::new();
        let blur1 = gate.transition(false);
        assert!(gate.should_hide(blur1));

        let focus = gate.transition(true);
        assert!(!gate.should_hide(blur1));
        assert!(!gate.should_hide(focus));

        let blur2 = gate.transition(false);
        assert!(!gate.should_hide(blur1));
        assert!(gate.should_hide(blur2));
    }

    #[test]
    fn target_position_places_box_on_cursor_monitor_and_handles_hidpi_and_fallback() {
        let primary = ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
        };
        let secondary = ScreenRect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 2.0,
        };
        assert_eq!(target_position((100.0, 100.0), &[]), None);
        assert_eq!(
            target_position((500.0, 200.0), &[primary, secondary]),
            Some((660.0, 237.6))
        );
        assert_eq!(
            target_position((-100.0, 100.0), &[primary, secondary]),
            Some((-780.0, 118.8))
        );
        assert_eq!(
            target_position((9999.0, 9999.0), &[primary, secondary]),
            Some((660.0, 237.6))
        );
        let bad_scale = ScreenRect {
            scale: 0.0,
            ..primary
        };
        assert_eq!(
            target_position((10.0, 10.0), &[bad_scale]),
            Some((660.0, 237.6))
        );
    }

    #[test]
    fn clamp_height_bounds_finite_values_and_ignores_non_finite() {
        assert_eq!(clamp_height(10.0), Some(MIN_HEIGHT));
        assert_eq!(clamp_height(180.0), Some(180.0));
        assert_eq!(clamp_height(999.0), Some(MAX_HEIGHT));
        assert_eq!(clamp_height(f64::NAN), None);
        assert_eq!(clamp_height(f64::INFINITY), None);
        assert_eq!(clamp_height(f64::NEG_INFINITY), None);
    }
}
