//! The app's own file in Mandor's data folder, `app.json`: settings, the Tim list and
//! the project folders with the Tim each one used last. Tim live here, not in the
//! repository, so they are never committed.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use mandor_core::provider::Provider;
use mandor_core::team::Team;
use mandor_core::{CliId, Lang, tr};
use serde::{Deserialize, Serialize};

pub(crate) const APP_FILE: &str = "app.json";

/// What was saved last, a second time: for when `app.json` itself is broken or cannot be read.
const COPY_FILE: &str = "app.json.bak";
pub(crate) const APP_SCHEMA: &str = "mandor.app/v0";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    /// The first-run screen was shown and closed.
    pub first_run_done: bool,
    /// Closing the window hides it to the tray even with no task running.
    pub keep_in_tray: bool,
    /// Experimental adapters the user turned on (agy, opencode, omp).
    pub experimental: Vec<CliId>,
    /// Codex workers run through `codex app-server` instead of `codex exec` (opt-in).
    pub codex_app_server: bool,
    /// No Windows notifications when a task needs the user or ends (on by default).
    pub mute_notifications: bool,
    /// The notifications leave out the task's goal and folder, for a shared screen (off by default).
    pub hide_notification_text: bool,
    /// The language of the window, the tray and the notifications (English by default).
    pub language: Lang,
    /// The editor that files open in (see `editor.rs`); the first one found without it.
    pub editor: Option<String>,
    /// The shortcut that opens the box for a quick task over any program (see `quick.rs`); off without it.
    pub quick_task: Option<String>,
}

/// What tasks that write may do in a folder (Shift+Tab in the conversation).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WriteMode {
    /// Baca saja: tasks for the Penulis kode and Penguji roles are refused.
    ReadOnly,
    /// Tulis dengan persetujuan: changes wait for Terapkan or Buang.
    Approve,
    /// Tulis otomatis dengan undo: an edit is applied when its scope is clean and the
    /// check passes.
    #[default]
    Auto,
}

/// Most characters of one note.
const MAX_NOTE_CHARS: usize = 1000;
/// Most characters of all notes of a folder together.
const MAX_NOTES_CHARS: usize = 4000;

/// Who wrote a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NoteBy {
    User,
    /// The main agent, through `mandor_note`.
    Main,
}

/// What the tasks of a folder do not show: a goal, a decision, a limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub id: u32,
    pub text: String,
    pub by: NoteBy,
    pub at_unix: i64,
}

/// `text` trimmed, when it fits next to the `used` characters of the other notes.
fn note_text(text: &str, used: usize) -> Result<String, String> {
    let text = text.trim();
    let chars = text.chars().count();
    if !(1..=MAX_NOTE_CHARS).contains(&chars) {
        return Err(tr!(
            "A note has 1 to {MAX_NOTE_CHARS} characters; this one has {chars}",
            "Satu catatan berisi 1 sampai {MAX_NOTE_CHARS} karakter; yang ini {chars}"
        ));
    }
    if used + chars > MAX_NOTES_CHARS {
        return Err(tr!(
            "The notes of a folder hold at most {MAX_NOTES_CHARS} characters: {used} are used and this note has {chars}",
            "Catatan satu folder paling banyak {MAX_NOTES_CHARS} karakter: sudah terpakai {used} dan catatan ini {chars}"
        ));
    }
    Ok(text.to_string())
}

fn chars_of<'a>(notes: impl Iterator<Item = &'a Note>) -> usize {
    notes.map(|n| n.text.chars().count()).sum()
}

fn note_gone() -> String {
    tr!("the note is gone", "catatan itu sudah tidak ada")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Project {
    pub path: String,
    /// The Tim this folder used last.
    #[serde(default)]
    pub team_id: Option<String>,
    #[serde(default)]
    pub last_opened_unix: i64,
    #[serde(default)]
    pub write_mode: WriteMode,
    /// Applies to every helper run in this folder, including MCP requests.
    #[serde(default)]
    pub spending: mandor_core::SpendingMode,
    /// The check command for tasks that write in this folder (`/cek`), typed by the user.
    #[serde(default)]
    pub accept: Option<String>,
    /// Run in a fresh worktree before the worker of a task that writes (`/setup`).
    #[serde(default)]
    pub setup: Option<String>,
    /// The picture command of a folder (`/picture`), run in two private copies for the
    /// before and after pictures of a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The command that starts the program of a folder, run in a private copy with the waiting
    /// changes of a task when the user wants to see it before deciding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub try_out: Option<String>,
    /// The version of the folder's `mandor.json` the user last answered (used or
    /// ignored), so the question comes back only when the file changes.
    #[serde(default)]
    pub mandor_json_seen: Option<String>,
    /// Minutes a task from the window may take in all (`/batas`), 1 to 600.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_minutes: Option<u32>,
    /// USD a task from the window may cost (`/anggaran`), above 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    /// Most runs a task from the window may take until the check passes (`/putaran`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u8>,
    /// When the topic of this folder started (`/new`), in seconds: earlier tasks stay out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_unix: Option<i64>,
    /// The notes of the folder, oldest first. `/new` keeps them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
}

impl Project {
    /// The notes as a task and the main agent read them.
    pub fn note_texts(&self) -> Vec<String> {
        self.notes.iter().map(|n| n.text.clone()).collect()
    }
}

/// Longest time limit a folder can set.
const MAX_LIMIT_MINUTES: u32 = 600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct AppConfig {
    pub schema: String,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub teams: Vec<Team>,
    /// Most recently opened first.
    #[serde(default)]
    pub projects: Vec<Project>,
    /// The custom providers the user added. Their keys are not here.
    #[serde(default)]
    pub providers: Vec<Provider>,
    /// The window was closed once while tasks ran, and the user was told where Mandor went.
    /// Not a setting: the window neither shows nor sends it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub told_tray: bool,
    /// The file could not be read at the start, and there was no copy: where it goes before the
    /// first save.
    #[serde(skip)]
    unread: Option<PathBuf>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema: APP_SCHEMA.into(),
            settings: Settings::default(),
            teams: vec![],
            projects: vec![],
            providers: vec![],
            told_tray: false,
            unread: None,
        }
    }
}

/// Why the app's file is not in use. It is kept as data so that the text follows the
/// language chosen after the start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigWarning {
    NoDataDir,
    Unreadable {
        path: PathBuf,
        error: String,
    },
    Broken {
        path: PathBuf,
        error: String,
        aside: PathBuf,
    },
    /// The settings come from the copy, so nothing is missing.
    Restored {
        path: PathBuf,
        error: String,
    },
}

impl ConfigWarning {
    pub fn text(&self) -> String {
        match self {
            Self::NoDataDir => tr!(
                "Mandor's data folder was not found; set MANDOR_DATA_DIR",
                "Folder data Mandor tidak ditemukan; atur MANDOR_DATA_DIR"
            ),
            Self::Unreadable { path, error } => tr!(
                "cannot read {}: {error}",
                "{} tidak bisa dibaca: {error}",
                path.display()
            ),
            Self::Broken { path, error, aside } => tr!(
                "{} is broken ({error}) and was saved as {}",
                "{} rusak ({error}) dan disimpan sebagai {}",
                path.display(),
                aside.display()
            ),
            Self::Restored { path, error } => tr!(
                "{} could not be read ({error}). Mandor uses the copy of your last change, so nothing is missing",
                "{} tidak bisa dibaca ({error}). Mandor memakai salinan perubahan terakhirmu, jadi tidak ada yang hilang",
                path.display()
            ),
        }
    }
}

/// Reads a file that a virus scanner or a sync program may hold for a moment.
fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    for _ in 0..5 {
        match fs::read(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            read => return read,
        }
    }
    fs::read(path)
}

/// `app.json.<why>`, or with a number when an earlier file has that name.
fn free_name(data_dir: &Path, why: &str) -> PathBuf {
    let first = data_dir.join(format!("{APP_FILE}.{why}"));
    (2..100)
        .map(|n| data_dir.join(format!("{APP_FILE}.{why}{n}")))
        .fold(first, |free, next| if free.exists() { next } else { free })
}

impl AppConfig {
    /// Reads `app.json`. A missing file is a first run. One that is broken or cannot be read is
    /// replaced by the copy of the last save; without a copy it is kept aside, never overwritten.
    pub fn load(data_dir: &Path) -> (Self, Option<ConfigWarning>) {
        let path = data_dir.join(APP_FILE);
        let read = match read_patiently(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return (Self::default(), None),
            read => read.map_err(|e| e.to_string()),
        };
        let locked = read.is_err();
        let error = match read
            .and_then(|b| serde_json::from_slice::<Self>(&b).map_err(|e| e.to_string()))
        {
            Ok(c) => {
                // The first start of a version that keeps a copy.
                if !data_dir.join(COPY_FILE).exists() {
                    let _ = c.write_to(data_dir, COPY_FILE);
                }
                return (c, None);
            }
            Err(e) => e,
        };
        let copy = fs::read(data_dir.join(COPY_FILE)).ok();
        let copy = copy.and_then(|b| serde_json::from_slice::<Self>(&b).ok());
        if locked {
            return match copy {
                Some(c) => (c, Some(ConfigWarning::Restored { path, error })),
                None => {
                    let unread = Self {
                        unread: Some(free_name(data_dir, "unread")),
                        ..Self::default()
                    };
                    (unread, Some(ConfigWarning::Unreadable { path, error }))
                }
            };
        }
        let aside = free_name(data_dir, "broken");
        let _ = fs::rename(&path, &aside);
        match copy {
            Some(c) => {
                let _ = c.write_to(data_dir, APP_FILE);
                (c, Some(ConfigWarning::Restored { path, error }))
            }
            None => (
                Self::default(),
                Some(ConfigWarning::Broken { path, error, aside }),
            ),
        }
    }

    /// Writes `app.json` and its copy, each through a temporary file, so a crash or a power cut
    /// never leaves half a file. A file that could not be read at the start is moved aside first;
    /// while that fails nothing is saved, because its teams and folders are not in `self`.
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
        if let Some(aside) = self.unread.as_ref().filter(|p| !p.exists()) {
            let path = data_dir.join(APP_FILE);
            if let Err(e) = fs::rename(&path, aside)
                && e.kind() != ErrorKind::NotFound
            {
                return Err(tr!(
                    "{} still cannot be read, so nothing was saved over it: {e}. Close the program that uses it and start Mandor again",
                    "{} masih tidak bisa dibaca, jadi tidak ditimpa: {e}. Tutup program yang memakainya, lalu buka Mandor lagi",
                    path.display()
                ));
            }
        }
        self.write_to(data_dir, APP_FILE)?;
        // Best effort: the file itself is written.
        let _ = self.write_to(data_dir, COPY_FILE);
        Ok(())
    }

    fn write_to(&self, data_dir: &Path, name: &str) -> Result<(), String> {
        let path = data_dir.join(name);
        let tmp = data_dir.join(format!("{name}.tmp"));
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())? + "\n";
        fs::File::create(&tmp)
            .and_then(|mut f| {
                f.write_all(text.as_bytes())?;
                f.sync_all()
            })
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn team(&self, id: &str) -> Option<&Team> {
        self.teams.iter().find(|t| t.id == id)
    }

    /// Adds or replaces a Tim by id.
    pub fn upsert_team(&mut self, team: Team) {
        match self.teams.iter_mut().find(|t| t.id == team.id) {
            Some(slot) => *slot = team,
            None => self.teams.push(team),
        }
    }

    /// Removes a Tim; folders that used it forget it.
    pub fn delete_team(&mut self, id: &str) {
        self.teams.retain(|t| t.id != id);
        for p in &mut self.projects {
            if p.team_id.as_deref() == Some(id) {
                p.team_id = None;
            }
        }
    }

    /// Moves a folder to the top of the list, adding it when new.
    pub fn touch_project(&mut self, path: &str, now_unix: i64) -> &Project {
        let mut project = match self.projects.iter().position(|p| same_path(&p.path, path)) {
            Some(i) => self.projects.remove(i),
            None => Project {
                path: path.to_string(),
                team_id: None,
                last_opened_unix: now_unix,
                write_mode: WriteMode::default(),
                spending: Default::default(),
                accept: None,
                setup: None,
                picture: None,
                try_out: None,
                mandor_json_seen: None,
                limit_minutes: None,
                budget_usd: None,
                rounds: None,
                // state.db may still hold tasks from before the folder was removed from the list.
                topic_unix: Some(now_unix),
                notes: vec![],
            },
        };
        project.last_opened_unix = now_unix;
        // The list has no end: a folder that left it by itself would lose its team, its notes and
        // its write mode without a word. The user takes folders out with "Forget folder".
        self.projects.insert(0, project);
        &self.projects[0]
    }

    pub fn set_project_team(&mut self, path: &str, team_id: Option<String>) {
        if let Some(p) = self.projects.iter_mut().find(|p| same_path(&p.path, path)) {
            p.team_id = team_id;
        }
    }

    pub fn project(&self, path: &str) -> Option<&Project> {
        self.projects.iter().find(|p| same_path(&p.path, path))
    }

    /// Sets how tasks that write work in a folder. An empty check command clears it.
    pub fn set_project_write(
        &mut self,
        path: &str,
        mode: WriteMode,
        accept: Option<String>,
    ) -> Result<(), String> {
        let accept = accept
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty());
        if let Some(a) = &accept {
            mandor_core::spec::validate_accept(a).map_err(|e| e.message)?;
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.write_mode = mode;
        p.accept = accept;
        Ok(())
    }

    /// Sets the setup command of a folder. An empty one clears it.
    pub fn set_project_setup(&mut self, path: &str, setup: Option<String>) -> Result<(), String> {
        let setup = setup
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty());
        if let Some(a) = &setup {
            mandor_core::spec::validate_setup(a).map_err(|e| e.message)?;
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.setup = setup;
        Ok(())
    }

    /// Sets the picture command of a folder. An empty one clears it; a line break or overlong command is refused.
    pub fn set_project_picture(
        &mut self,
        path: &str,
        picture: Option<String>,
    ) -> Result<(), String> {
        let picture = picture
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty());
        let max = mandor_core::spec::MAX_ACCEPT_BYTES;
        if picture
            .as_deref()
            .is_some_and(|a| a.len() > max || a.contains(['\n', '\r', '\0']))
        {
            return Err(tr!(
                "The picture command must be one line of at most {max} bytes",
                "Perintah gambar harus satu baris dan paling banyak {max} byte"
            ));
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.picture = picture;
        Ok(())
    }

    /// Sets the command that starts the program of a folder. An empty one clears it; a line break or overlong command is refused.
    pub fn set_project_try_out(
        &mut self,
        path: &str,
        try_out: Option<String>,
    ) -> Result<(), String> {
        let try_out = try_out
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty());
        let max = mandor_core::spec::MAX_ACCEPT_BYTES;
        if try_out
            .as_deref()
            .is_some_and(|a| a.len() > max || a.contains(['\n', '\r', '\0']))
        {
            return Err(tr!(
                "The command must be one line of at most {max} bytes",
                "Perintahnya harus satu baris dan paling banyak {max} byte"
            ));
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.try_out = try_out;
        Ok(())
    }

    /// Sets the rounds of a folder; `None` clears them. A value out of range is refused
    /// and nothing changes.
    pub fn set_project_rounds(&mut self, path: &str, rounds: Option<f64>) -> Result<(), String> {
        let range = mandor_core::ladder::ROUNDS;
        let (min, max) = (*range.start(), *range.end());
        let rounds = match rounds {
            None => None,
            Some(r) if r.fract() == 0.0 && (f64::from(min)..=f64::from(max)).contains(&r) => {
                Some(r as u8)
            }
            Some(_) => {
                return Err(tr!(
                    "Rounds must be a whole number from {min} to {max}",
                    "Putaran harus bilangan bulat {min} sampai {max}"
                ));
            }
        };
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.rounds = rounds;
        Ok(())
    }

    /// Sets the limits of a folder; `None` clears one. A value out of range is refused
    /// and nothing changes.
    pub fn set_project_limits(
        &mut self,
        path: &str,
        limit_minutes: Option<f64>,
        budget_usd: Option<f64>,
    ) -> Result<(), String> {
        let limit_minutes = match limit_minutes {
            None => None,
            Some(m) if m.fract() == 0.0 && (1.0..=f64::from(MAX_LIMIT_MINUTES)).contains(&m) => {
                Some(m as u32)
            }
            Some(_) => {
                return Err(tr!(
                    "The time limit must be 1 to {MAX_LIMIT_MINUTES} minutes",
                    "Batas waktu harus 1 sampai {MAX_LIMIT_MINUTES} menit"
                ));
            }
        };
        if budget_usd.is_some_and(|b| !(b.is_finite() && b > 0.0)) {
            return Err(tr!(
                "The budget must be more than 0 USD",
                "Anggaran harus lebih dari 0 USD"
            ));
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.limit_minutes = limit_minutes;
        p.budget_usd = budget_usd;
        Ok(())
    }

    /// Starts a topic in a folder. The later of the old and the new start wins, so that the
    /// hand-over of an old value never undoes a newer `/new`.
    pub fn set_project_topic(
        &mut self,
        path: &str,
        at_unix: i64,
        now_unix: i64,
    ) -> Result<(), String> {
        if !(0..=now_unix).contains(&at_unix) {
            return Err(tr!(
                "The start of a topic cannot be in the future",
                "Awal topik tidak boleh di masa depan"
            ));
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.topic_unix = p.topic_unix.max(Some(at_unix));
        Ok(())
    }

    fn notes_mut(&mut self, path: &str) -> Result<&mut Vec<Note>, String> {
        self.projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .map(|p| &mut p.notes)
            .ok_or_else(open_folder_first)
    }

    pub fn add_note(
        &mut self,
        path: &str,
        text: &str,
        by: NoteBy,
        now_unix: i64,
    ) -> Result<(), String> {
        let notes = self.notes_mut(path)?;
        let text = note_text(text, chars_of(notes.iter()))?;
        let id = notes
            .iter()
            .map(|n| n.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        notes.push(Note {
            id,
            text,
            by,
            at_unix: now_unix,
        });
        Ok(())
    }

    /// Changes the text of a note, which is the user's from then on.
    pub fn edit_note(&mut self, path: &str, id: u32, text: &str) -> Result<(), String> {
        let notes = self.notes_mut(path)?;
        let text = note_text(text, chars_of(notes.iter().filter(|n| n.id != id)))?;
        let note = notes
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or_else(note_gone)?;
        note.text = text;
        note.by = NoteBy::User;
        Ok(())
    }

    pub fn remove_note(&mut self, path: &str, id: u32) -> Result<(), String> {
        let notes = self.notes_mut(path)?;
        let at = notes
            .iter()
            .position(|n| n.id == id)
            .ok_or_else(note_gone)?;
        notes.remove(at);
        Ok(())
    }

    /// The user's answer to a folder's `mandor.json`: its suggestions are used when
    /// `file` is given, and this version of the file is not asked about again.
    pub fn answer_project_file(
        &mut self,
        path: &str,
        fingerprint: String,
        file: Option<&mandor_core::project_file::ProjectFile>,
    ) -> Result<(), String> {
        if let Some(f) = file {
            if let Some(mode) = f.mode.as_deref() {
                let mode: WriteMode = serde_json::from_value(serde_json::Value::from(mode))
                    .map_err(|_| tr!("unknown mode {mode:?}", "mode {mode:?} tidak dikenal"))?;
                let accept = f
                    .check
                    .clone()
                    .or_else(|| self.project(path).and_then(|p| p.accept.clone()));
                self.set_project_write(path, mode, accept)?;
            } else if let Some(check) = &f.check {
                let mode = self.project(path).map(|p| p.write_mode).unwrap_or_default();
                self.set_project_write(path, mode, Some(check.clone()))?;
            }
            if let Some(setup) = &f.setup {
                self.set_project_setup(path, Some(setup.clone()))?;
            }
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, path))
            .ok_or_else(open_folder_first)?;
        p.mandor_json_seen = Some(fingerprint);
        Ok(())
    }

    /// The folder `from` is at `to` now. Everything of it goes along: the team, the settings,
    /// the notes and the topic.
    pub fn move_project(&mut self, from: &str, to: &str) -> Result<Project, String> {
        if self.project(to).is_some() {
            return Err(tr!(
                "{to} is already in the list, with its own conversation",
                "{to} sudah ada di daftar, dengan percakapannya sendiri"
            ));
        }
        let p = self
            .projects
            .iter_mut()
            .find(|p| same_path(&p.path, from))
            .ok_or_else(open_folder_first)?;
        p.path = to.to_string();
        Ok(p.clone())
    }

    pub fn forget_project(&mut self, path: &str) {
        self.projects.retain(|p| !same_path(&p.path, path));
    }
}

/// The message of a command that needs a folder of the list.
pub(crate) fn open_folder_first() -> String {
    tr!(
        "Open the project folder first",
        "Buka folder proyeknya dulu"
    )
}

/// Windows paths compare without case.
pub(crate) fn same_path(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// A new id for a Tim: time plus a little randomness, enough for one user's list.
pub(crate) fn new_team_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    let mut h = RandomState::new().build_hasher();
    h.write_u128(now);
    format!("tim-{now:x}-{:08x}", h.finish() as u32)
}

/// Resolves a folder the user picked to its canonical form, so the same folder is one
/// project however it was typed.
pub(crate) fn canonical_folder(path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    let c = fs::canonicalize(p).map_err(|e| format!("{path}: {e}"))?;
    if !c.is_dir() {
        return Err(tr!("{path} is not a folder", "{path} bukan folder"));
    }
    Ok(strip_verbatim(c))
}

/// `canonicalize` on Windows returns `\\?\C:\...`; the plain form is what users and
/// worker CLIs expect.
pub(crate) fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest.to_string());
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandor_core::team::templates;

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut c, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none());
        assert!(!c.settings.first_run_done);
        let mut team = templates().remove(0).team;
        team.id = new_team_id();
        c.upsert_team(team.clone());
        c.touch_project("/work/a", 1);
        c.set_project_team("/work/a", Some(team.id.clone()));
        c.settings.first_run_done = true;
        c.save(dir.path()).expect("save");

        let (back, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none());
        assert_eq!(back, c);
        assert_eq!(back.projects[0].team_id.as_deref(), Some(team.id.as_str()));
    }

    #[test]
    fn notes_keep_their_limits_and_say_who_wrote_them() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut c, _) = AppConfig::load(dir.path());
        c.touch_project("/work/a", 1);
        // An old file has no notes, and a folder without any saves none.
        c.save(dir.path()).expect("save");
        let saved = fs::read_to_string(dir.path().join(APP_FILE)).expect("read");
        assert!(!saved.contains("notes"), "{saved}");
        assert!(AppConfig::load(dir.path()).0.projects[0].notes.is_empty());

        assert!(c.add_note("/work/b", "x", NoteBy::User, 1).is_err());
        for refused in ["  ".to_string(), "é".repeat(1001)] {
            assert!(c.add_note("/work/a", &refused, NoteBy::User, 1).is_err());
        }
        for _ in 0..3 {
            c.add_note("/work/a", &"é".repeat(1000), NoteBy::Main, 2)
                .expect("add");
        }
        c.add_note("/work/a", &"x".repeat(990), NoteBy::Main, 3)
            .expect("add");
        let full = c
            .add_note("/work/a", &"y".repeat(11), NoteBy::User, 4)
            .expect_err("over");
        assert!(full.contains("3990") && full.contains("11"), "{full}");
        // An edit counts the other notes only, and makes the note the user's.
        c.edit_note("/work/a", 4, &format!(" {} ", "z".repeat(1000)))
            .expect("edit");
        assert!(c.edit_note("/work/a", 9, "x").is_err());
        c.remove_note("/work/a", 1).expect("remove");
        assert!(c.remove_note("/work/a", 1).is_err());
        c.add_note("/work/a", " last ", NoteBy::User, 5)
            .expect("add");
        c.save(dir.path()).expect("save");

        let notes = AppConfig::load(dir.path()).0.projects[0].notes.clone();
        let who: Vec<(u32, NoteBy)> = notes.iter().map(|n| (n.id, n.by)).collect();
        use NoteBy::{Main, User};
        assert_eq!(who, [(2, Main), (3, Main), (4, User), (5, User)]);
        assert_eq!(notes[3].text, "last");
    }

    #[test]
    fn a_topic_start_is_kept_only_forward_and_old_files_have_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut c, _) = AppConfig::load(dir.path());
        c.touch_project("/work/a", 1);
        // An old file has no topic start: the field is missing from what is saved.
        c.projects[0].topic_unix = None;
        c.save(dir.path()).expect("save");
        let saved = fs::read_to_string(dir.path().join(APP_FILE)).expect("read");
        assert!(!saved.contains("topic_unix"), "{saved}");
        assert_eq!(AppConfig::load(dir.path()).0.projects[0].topic_unix, None);

        for refused in [-1, 101] {
            assert!(c.set_project_topic("/work/a", refused, 100).is_err());
        }
        assert!(c.set_project_topic("/work/b", 50, 100).is_err());
        c.set_project_topic("/work/a", 50, 100).expect("set");
        c.set_project_topic("/work/a", 40, 100).expect("set");
        c.save(dir.path()).expect("save");
        assert_eq!(
            AppConfig::load(dir.path()).0.projects[0].topic_unix,
            Some(50)
        );
    }

    #[test]
    fn a_new_folder_starts_its_topic_at_the_open_time_and_a_known_one_keeps_it() {
        let mut c = AppConfig::default();
        c.touch_project("/work/a", 10);
        assert_eq!(c.projects[0].topic_unix, Some(10));
        c.forget_project("/work/a");
        c.touch_project("/work/a", 50);
        assert_eq!(c.projects[0].topic_unix, Some(50));
        c.touch_project("/work/a", 60);
        assert_eq!(c.projects[0].topic_unix, Some(50));
    }

    #[test]
    fn an_old_file_without_mute_notifications_keeps_them_on() {
        let dir = tempfile::tempdir().expect("tempdir");
        let text = r#"{"schema":"mandor.app/v0","settings":{"first_run_done":true}}"#;
        fs::write(dir.path().join(APP_FILE), text).expect("write");
        let (c, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none());
        assert!(c.settings.first_run_done);
        assert!(!c.settings.mute_notifications);
        assert!(!c.settings.hide_notification_text);
    }

    #[test]
    fn the_language_is_english_unless_the_file_says_indonesian() {
        let dir = tempfile::tempdir().expect("tempdir");
        for (settings, want) in [
            (r#"{}"#, Lang::En),
            (r#"{"language":"id"}"#, Lang::Id),
            (r#"{"language":"fr"}"#, Lang::En),
            (r#"{"language":null}"#, Lang::En),
        ] {
            let text = format!(r#"{{"schema":"mandor.app/v0","settings":{settings}}}"#);
            fs::write(dir.path().join(APP_FILE), text).expect("write");
            let (c, warn) = AppConfig::load(dir.path());
            assert!(warn.is_none(), "{settings}");
            assert_eq!(c.settings.language, want, "{settings}");
        }
    }

    #[test]
    fn providers_load_from_old_files_and_with_unknown_fields() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(APP_FILE);
        fs::write(&path, format!(r#"{{"schema":"{APP_SCHEMA}"}}"#)).expect("write");
        let (config, warning) = AppConfig::load(dir.path());
        assert!(warning.is_none() && config.providers.is_empty());

        let mut with_team = AppConfig::default();
        let mut team = templates().remove(0).team;
        team.id = "t1".into();
        with_team.upsert_team(team);
        let mut json = serde_json::to_value(&with_team).expect("json");
        json["providers"] = serde_json::json!([{
            "id": "my-gw",
            "name": "My GW",
            "api": "openai_chat",
            "base_url": "https://a.example/v1",
            "from_a_newer_version": true
        }]);
        fs::write(&path, json.to_string()).expect("write");
        let (config, warning) = AppConfig::load(dir.path());
        assert!(warning.is_none(), "{warning:?}");
        assert_eq!(config.teams, with_team.teams);
        assert_eq!(config.providers[0].id, "my-gw");
    }

    fn with_team() -> AppConfig {
        let mut c = AppConfig::default();
        c.upsert_team(templates().remove(0).team);
        c.touch_project("/work/a", 1);
        c
    }

    #[test]
    fn a_broken_file_is_replaced_by_the_copy() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(APP_FILE);
        let saved = with_team();
        saved.save(dir.path()).expect("save");
        // Not even text, as after a power cut.
        for (n, broken) in [&b"\0\0\0"[..], b"{not json", b""].into_iter().enumerate() {
            fs::write(&path, broken).expect("write");
            let (c, warn) = AppConfig::load(dir.path());
            assert_eq!(c, saved);
            assert!(matches!(warn, Some(ConfigWarning::Restored { .. })));
            assert_eq!(AppConfig::load(dir.path()), (saved.clone(), None));
            let name = if n == 0 {
                "broken".into()
            } else {
                format!("broken{}", n + 1)
            };
            assert_eq!(
                fs::read(dir.path().join(format!("{APP_FILE}.{name}")))
                    .ok()
                    .as_deref(),
                Some(broken)
            );
        }
    }

    #[test]
    fn a_file_of_an_older_version_gets_its_copy_at_the_start() {
        let dir = tempfile::tempdir().expect("tempdir");
        let saved = with_team();
        saved.save(dir.path()).expect("save");
        fs::remove_file(dir.path().join(COPY_FILE)).expect("remove");
        AppConfig::load(dir.path());
        fs::write(dir.path().join(APP_FILE), "").expect("write");
        assert_eq!(AppConfig::load(dir.path()).0, saved);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_overwritten() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A folder in its place cannot be read as a file, on every system and for every user.
        let path = dir.path().join(APP_FILE);
        fs::create_dir(&path).expect("mkdir");
        fs::write(path.join("mine"), "x").expect("write");
        let (mut c, warn) = AppConfig::load(dir.path());
        assert!(matches!(warn, Some(ConfigWarning::Unreadable { .. })));
        for folder in ["/work/a", "/work/b"] {
            c.touch_project(folder, 1);
            c.save(dir.path()).expect("save");
        }
        assert!(dir.path().join("app.json.unread/mine").exists());
        assert_eq!(AppConfig::load(dir.path()).0.projects.len(), 2);
        // With a copy the settings are there at once.
        fs::remove_file(&path).expect("remove");
        fs::create_dir(&path).expect("mkdir");
        let (c, warn) = AppConfig::load(dir.path());
        assert_eq!(c.projects.len(), 2);
        assert!(matches!(warn, Some(ConfigWarning::Restored { .. })));
    }

    #[test]
    fn many_folders_keep_their_settings() {
        let mut c = AppConfig::default();
        c.touch_project("/work/0", 0);
        c.set_project_write("/work/0", WriteMode::ReadOnly, None)
            .expect("mode");
        for n in 1..100 {
            c.touch_project(&format!("/work/{n}"), n);
        }
        let first = c.project("/work/0").expect("still there");
        assert_eq!(first.write_mode, WriteMode::ReadOnly);
    }

    #[test]
    fn a_broken_file_is_kept_aside() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(APP_FILE), "{not json").expect("write");
        let (c, warn) = AppConfig::load(dir.path());
        assert_eq!(c, AppConfig::default());
        assert!(warn.is_some());
        assert!(dir.path().join("app.json.broken").exists());
    }

    #[test]
    fn a_folder_that_moved_keeps_everything_and_takes_no_place_of_another() {
        let mut c = AppConfig::default();
        c.touch_project("/b", 1);
        c.touch_project("/a", 2);
        c.set_project_team("/a", Some("t1".into()));
        c.add_note("/a", "remember", NoteBy::User, 5).expect("note");
        assert!(c.move_project("/a", "/b").is_err());
        assert!(c.move_project("/nowhere", "/c").is_err());
        let before = c.project("/a").cloned().expect("folder");
        let moved = c.move_project("/a", "/work/a").expect("moved");
        assert_eq!(moved.path, "/work/a");
        let expected = Project {
            path: "/work/a".into(),
            ..before
        };
        assert_eq!(c.projects[0], expected);
        assert_eq!(c.projects.len(), 2);
        assert!(c.project("/a").is_none());
    }

    #[test]
    fn projects_move_to_the_top_and_forget_deleted_teams() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        c.touch_project("/b", 2);
        c.set_project_team("/a", Some("t1".into()));
        c.touch_project("/a", 3);
        assert_eq!(c.projects[0].path, "/a");
        assert_eq!(c.projects[0].team_id.as_deref(), Some("t1"));
        assert_eq!(c.projects.len(), 2);
        c.delete_team("t1");
        assert_eq!(c.projects[0].team_id, None);
        c.forget_project("/b");
        assert_eq!(c.projects.len(), 1);
    }

    #[test]
    fn write_settings_per_folder() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        assert_eq!(c.projects[0].write_mode, WriteMode::Auto);
        c.set_project_write("/a", WriteMode::Approve, Some("  cargo test ".into()))
            .expect("set");
        assert_eq!(c.projects[0].accept.as_deref(), Some("cargo test"));
        assert!(
            c.set_project_write("/a", WriteMode::Auto, Some("a\nb".into()))
                .is_err()
        );
        c.set_project_write("/a", WriteMode::ReadOnly, Some(" ".into()))
            .expect("clear");
        assert_eq!(c.projects[0].accept, None);
        assert!(c.set_project_write("/nope", WriteMode::Auto, None).is_err());
        // Folders saved by 0.2 load with the defaults.
        let old: Project =
            serde_json::from_str(r#"{"path":"/x","team_id":null,"last_opened_unix":1}"#)
                .expect("old project");
        assert_eq!(old.write_mode, WriteMode::Auto);
        assert_eq!(old.spending, mandor_core::SpendingMode::Automatic);
        assert_eq!(old.accept, None);
    }

    #[test]
    fn limits_per_folder_are_kept_and_cleared() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        c.set_project_limits("/a", Some(90.0), Some(2.5))
            .expect("set");
        c.save(dir.path()).expect("save");
        let (back, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none());
        assert_eq!(back.projects[0].limit_minutes, Some(90));
        assert_eq!(back.projects[0].budget_usd, Some(2.5));
        for minutes in [1.0, 600.0] {
            c.set_project_limits("/a", Some(minutes), None)
                .expect("edge");
        }
        c.set_project_limits("/a", None, None).expect("clear");
        assert_eq!(c.projects[0].limit_minutes, None);
        assert_eq!(c.projects[0].budget_usd, None);
        assert!(c.set_project_limits("/nope", None, None).is_err());
    }

    #[test]
    fn limits_outside_the_range_are_refused_and_change_nothing() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        c.set_project_limits("/a", Some(30.0), Some(1.0))
            .expect("set");
        let before = c.clone();
        for minutes in [0.0, 601.0, -1.0, 1.5, f64::NAN, f64::INFINITY] {
            assert!(
                c.set_project_limits("/a", Some(minutes), None).is_err(),
                "{minutes}"
            );
        }
        for usd in [0.0, -2.0, f64::NAN, f64::INFINITY] {
            assert!(
                c.set_project_limits("/a", Some(5.0), Some(usd)).is_err(),
                "{usd}"
            );
        }
        assert_eq!(c, before);
    }

    #[test]
    fn an_old_file_without_limits_loads_and_none_are_written() {
        let dir = tempfile::tempdir().expect("tempdir");
        let text = r#"{"schema":"mandor.app/v0","projects":[{"path":"/x","team_id":null,"last_opened_unix":1,"write_mode":"auto","accept":null}]}"#;
        fs::write(dir.path().join(APP_FILE), text).expect("write");
        let (c, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none());
        assert_eq!(c.projects[0].limit_minutes, None);
        assert_eq!(c.projects[0].budget_usd, None);
        c.save(dir.path()).expect("save");
        let saved = fs::read_to_string(dir.path().join(APP_FILE)).expect("read");
        assert!(!saved.contains("limit_minutes"), "{saved}");
        assert!(!saved.contains("budget_usd"), "{saved}");
    }

    #[test]
    fn a_folder_file_is_used_only_when_answered() {
        use mandor_core::project_file::ProjectFile;
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        let f = ProjectFile::parse(r#"{"setup":"npm ci","check":"npm test","mode":"approve"}"#)
            .expect("file");
        c.answer_project_file("/a", f.fingerprint(), None)
            .expect("ignore");
        assert_eq!(c.projects[0].setup, None);
        assert_eq!(c.projects[0].write_mode, WriteMode::Auto);
        assert_eq!(
            c.projects[0].mandor_json_seen.as_deref(),
            Some(f.fingerprint().as_str())
        );
        c.answer_project_file("/a", f.fingerprint(), Some(&f))
            .expect("use");
        assert_eq!(c.projects[0].setup.as_deref(), Some("npm ci"));
        assert_eq!(c.projects[0].accept.as_deref(), Some("npm test"));
        assert_eq!(c.projects[0].write_mode, WriteMode::Approve);
        // A file with only a check keeps the folder's mode and setup.
        let g = ProjectFile::parse(r#"{"check":"cargo test"}"#).expect("file");
        c.answer_project_file("/a", g.fingerprint(), Some(&g))
            .expect("use");
        assert_eq!(c.projects[0].accept.as_deref(), Some("cargo test"));
        assert_eq!(c.projects[0].write_mode, WriteMode::Approve);
        assert_eq!(c.projects[0].setup.as_deref(), Some("npm ci"));
        c.set_project_setup("/a", Some(" ".into())).expect("clear");
        assert_eq!(c.projects[0].setup, None);
    }

    #[test]
    fn rounds_per_folder_take_whole_numbers_in_range_only() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        for rounds in [2.0, 20.0] {
            c.set_project_rounds("/a", Some(rounds)).expect("set");
            assert_eq!(c.projects[0].rounds, Some(rounds as u8));
        }
        for bad in [1.0, 21.0, 2.5, 0.0, -2.0, 258.0, f64::NAN] {
            assert!(c.set_project_rounds("/a", Some(bad)).is_err(), "{bad}");
            assert_eq!(c.projects[0].rounds, Some(20), "{bad}");
        }
        c.set_project_rounds("/a", None).expect("clear");
        assert_eq!(c.projects[0].rounds, None);
        assert!(c.set_project_rounds("/nope", Some(2.0)).is_err());
    }

    #[test]
    fn an_old_file_without_rounds_loads_and_none_is_written() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        let old = serde_json::to_string(&c).expect("json");
        assert!(!old.contains("rounds"), "{old}");
        let c: AppConfig = serde_json::from_str(&old).expect("load");
        assert_eq!(c.projects[0].rounds, None);
        let saved = serde_json::to_string(&c).expect("json");
        assert!(!saved.contains("rounds"), "{saved}");
    }

    #[test]
    fn picture_per_folder_is_trimmed_and_cleared() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        c.set_project_picture("/a", Some("  npm run shot  ".into()))
            .expect("set");
        assert_eq!(c.projects[0].picture.as_deref(), Some("npm run shot"));
        c.set_project_picture("/a", Some(" ".into()))
            .expect("clear");
        assert_eq!(c.projects[0].picture, None);
    }

    #[test]
    fn the_command_to_try_is_kept_per_folder_and_absent_in_old_files() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        assert!(!serde_json::to_string(&c).unwrap().contains("try_out"));
        c.set_project_try_out("/a", Some("  npm run dev  ".into()))
            .unwrap();
        assert_eq!(c.projects[0].try_out.as_deref(), Some("npm run dev"));
        assert!(c.set_project_try_out("/a", Some("a\nb".into())).is_err());
        assert_eq!(c.projects[0].try_out.as_deref(), Some("npm run dev"));
        c.set_project_try_out("/a", Some(" ".into())).unwrap();
        assert_eq!(c.projects[0].try_out, None);
    }

    #[test]
    fn a_picture_with_a_line_break_is_refused_and_changes_nothing() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        c.set_project_picture("/a", Some("npm run shot".into()))
            .expect("set");
        let before = c.clone();
        for bad in ["a\nb", "a\rb", "a\0b"] {
            assert!(
                c.set_project_picture("/a", Some(bad.into())).is_err(),
                "{bad:?}"
            );
        }
        assert_eq!(c, before);
    }

    #[test]
    fn an_old_file_without_picture_loads_and_none_is_written() {
        let dir = tempfile::tempdir().expect("tempdir");
        let text = r#"{"schema":"mandor.app/v0","projects":[{"path":"/x","team_id":null,"last_opened_unix":1,"write_mode":"auto","accept":null}]}"#;
        fs::write(dir.path().join(APP_FILE), text).expect("write");
        let (c, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none());
        assert_eq!(c.projects[0].picture, None);
        c.save(dir.path()).expect("save");
        let saved = fs::read_to_string(dir.path().join(APP_FILE)).expect("read");
        assert!(!saved.contains("picture"), "{saved}");
    }

    #[test]
    fn verbatim_prefixes_are_removed() {
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\work")),
            PathBuf::from(r"C:\work")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\srv\share")),
            PathBuf::from(r"\\srv\share")
        );
    }

    #[test]
    fn same_path_and_project_lookup_ignore_case_on_windows() {
        let mut c = AppConfig::default();
        let stored = if cfg!(windows) {
            r"C:\Work\Repo"
        } else {
            "/work/Repo"
        };
        let other_case = if cfg!(windows) {
            r"c:\work\repo"
        } else {
            "/work/repo"
        };
        c.touch_project(stored, 1);
        assert!(same_path(stored, stored));
        assert_eq!(same_path(stored, other_case), cfg!(windows));
        assert_eq!(c.project(other_case).is_some(), cfg!(windows));
    }

    #[test]
    fn migrating_0_2_to_0_4_data_dir_loads_into_0_1_x() {
        let dir = tempfile::tempdir().expect("tempdir");
        let legacy = r#"{
            "schema": "mandor.app/v0",
            "projects": [{ "path": "/legacy/repo", "team_id": "t1", "last_opened_unix": 1700000000 }],
            "settings": { "language": "en" }
        }"#;
        fs::write(dir.path().join(APP_FILE), legacy).expect("write legacy app.json");
        let (cfg, warn) = AppConfig::load(dir.path());
        assert!(warn.is_none(), "{warn:?}");
        assert_eq!(cfg.projects.len(), 1);
        let p = &cfg.projects[0];
        assert_eq!(p.write_mode, WriteMode::Auto);
        assert_eq!(p.spending, mandor_core::SpendingMode::Automatic);
        assert_eq!(p.accept, None);
        assert_eq!(p.setup, None);
        assert_eq!(p.picture, None);
        assert_eq!(p.try_out, None);
        assert_eq!(cfg.settings.quick_task, None);
        assert_eq!(cfg.settings.editor, None);

        cfg.save(dir.path()).expect("save migrated app.json");
        let (reloaded, warn2) = AppConfig::load(dir.path());
        assert!(warn2.is_none(), "{warn2:?}");
        assert_eq!(reloaded, cfg);

        let store = mandor_store::Store::open(&dir.path().join("state.db")).expect("open state.db");
        assert!(!store.is_read_only());
    }

    #[test]
    fn picture_and_try_out_enforce_max_accept_bytes() {
        let mut c = AppConfig::default();
        c.touch_project("/a", 1);
        let max = mandor_core::spec::MAX_ACCEPT_BYTES;
        let ok_cmd = "x".repeat(max);
        let too_long = "y".repeat(max + 1);

        c.set_project_picture("/a", Some(ok_cmd.clone())).unwrap();
        assert_eq!(c.projects[0].picture.as_deref(), Some(ok_cmd.as_str()));
        assert!(c.set_project_picture("/a", Some(too_long.clone())).is_err());
        assert_eq!(c.projects[0].picture.as_deref(), Some(ok_cmd.as_str()));

        c.set_project_try_out("/a", Some(ok_cmd.clone())).unwrap();
        assert_eq!(c.projects[0].try_out.as_deref(), Some(ok_cmd.as_str()));
        assert!(c.set_project_try_out("/a", Some(too_long)).is_err());
        assert_eq!(c.projects[0].try_out.as_deref(), Some(ok_cmd.as_str()));
    }
}
