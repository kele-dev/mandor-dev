//! The terminal panel: the folder's main agent (Claude Code or Codex) running in a
//! pseudo-terminal inside the window, typed in by the user.
//!
//! The window sends only what the user typed or pasted (`terminal_input`); nothing in the
//! app writes to a session by itself, presses Enter, or reads the output. The output goes
//! to the window as it is.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use mandor_core::tr;
use mandor_term::{TermAgent, Terminal, plan};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;

use crate::AppState;
use crate::commands::{no_team_yet, team_deleted};
use crate::config::open_folder_first;

/// The open sessions, by id.
#[derive(Debug, Default)]
pub(crate) struct TermHub {
    next: AtomicU32,
    sessions: Mutex<HashMap<u32, Arc<Terminal>>>,
}

impl TermHub {
    fn get(&self, id: u32) -> Result<Arc<Terminal>, String> {
        self.sessions
            .lock()
            .map_err(|_| broken())?
            .get(&id)
            .cloned()
            .ok_or_else(|| {
                tr!(
                    "this terminal is already closed",
                    "terminal ini sudah ditutup"
                )
            })
    }

    /// Sessions whose program still runs.
    pub fn live(&self) -> usize {
        self.sessions
            .lock()
            .map(|s| s.values().filter(|t| !t.has_exited()).count())
            .unwrap_or(0)
    }

    /// Ends every session (when the app quits).
    pub fn close_all(&self) {
        if let Ok(mut s) = self.sessions.lock() {
            for t in s.values() {
                t.kill();
            }
            s.clear();
        }
    }
}

fn broken() -> String {
    tr!("the terminal is broken", "terminal rusak")
}

/// What the window gets from a session.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum TermEvent {
    Output { data: String },
    Exit { code: Option<u32> },
}

#[derive(Debug, Serialize)]
pub(crate) struct TermInfo {
    id: u32,
    cli: &'static str,
    cli_name: &'static str,
    auth: &'static str,
}

/// Starts the main agent of the folder's Tim in the folder.
#[tauri::command]
pub(crate) fn terminal_open(
    state: State<'_, AppState>,
    project: String,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
) -> Result<TermInfo, String> {
    let (main, host) = {
        let c = state.config();
        let p = c.project(&project).ok_or_else(open_folder_first)?;
        let team_id = p.team_id.clone().ok_or_else(no_team_yet)?;
        let team = c.team(&team_id).ok_or_else(team_deleted)?;
        (team.main.clone(), crate::engine::session_env(&c.settings))
    };
    // The terminal could fall back to the claude.ai login, which would then go to the
    // custom address.
    if main.provider.is_some() {
        return Err(tr!(
            "The main agent cannot use a custom provider",
            "Agen utama belum bisa memakai provider kustom"
        ));
    }
    let agent = TermAgent {
        cli: main.cli,
        auth: main.auth,
        model: None,
    };
    let spec = plan(
        &agent,
        &host,
        &PathBuf::from(&project),
        cols,
        rows,
        state.pipe.link(),
    )?;
    let out = on_event.clone();
    let terminal = Terminal::spawn(
        &spec,
        move |data| {
            let _ = out.send(TermEvent::Output { data });
        },
        move |code| {
            let _ = on_event.send(TermEvent::Exit { code });
        },
    )?;
    let id = state.terms.next.fetch_add(1, Ordering::Relaxed) + 1;
    state
        .terms
        .sessions
        .lock()
        .map_err(|_| broken())?
        .insert(id, Arc::new(terminal));
    Ok(TermInfo {
        id,
        cli: main.cli.as_str(),
        cli_name: main.cli.display_name(),
        auth: main.auth.as_str(),
    })
}

/// What the user typed or pasted in the panel, as it is.
#[tauri::command]
pub(crate) fn terminal_input(
    state: State<'_, AppState>,
    id: u32,
    data: String,
) -> Result<(), String> {
    state.terms.get(id)?.write_input(data.as_bytes())
}

#[tauri::command]
pub(crate) fn terminal_resize(
    state: State<'_, AppState>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state.terms.get(id)?.resize(cols, rows)
}

/// Ends the program and forgets the session.
#[tauri::command]
pub(crate) fn terminal_close(state: State<'_, AppState>, id: u32) {
    let removed = state
        .terms
        .sessions
        .lock()
        .ok()
        .and_then(|mut s| s.remove(&id));
    if let Some(t) = removed {
        t.kill();
    }
}
