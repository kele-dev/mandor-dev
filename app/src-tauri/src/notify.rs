//! Windows notifications for a task that needs the user, or has ended, while the window is
//! not in front. A task from MCP notifies only when the user must act, because the main CLI
//! already gets its result. `ended` and `approval` hold the rules; `show` checks the rest
//! and shows the toast. `reset` and `remind` tell that a usage limit of a login has reset;
//! they show even when the window is in front, because the task may have ended hours ago
//! in another folder.

use std::path::Path;

use mandor_core::team::mention_label;
use mandor_core::{ApplyState, ApprovalKind, ErrorKind, RunStatus, WorkerResult, tr};
use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;
#[cfg(windows)]
use windows::Data::Xml::Dom::XmlDocument;
#[cfg(windows)]
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
#[cfg(windows)]
use windows::core::HSTRING;

#[cfg(windows)]
use crate::AppState;
use crate::engine::TaskInfo;
use crate::reminder::Reminder;

/// Event that asks the window to open a task, after its notification was clicked.
pub(crate) const EVENT_OPEN_TASK: &str = "mandor://open-task";

/// The scheme of the links a notification opens. The installer registers it from
/// `plugins.deep-link` in `tauri.conf.json`.
const SCHEME: &str = "mandor";

/// A task that a `mandor://open-task` link names. The window gets it as `project` and `task_id`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct OpenTask {
    pub project: String,
    pub task_id: String,
}

/// The task id becomes part of a path, so it must be exactly 26 ASCII letters or digits.
fn valid_task_id(id: &str) -> bool {
    id.len() == 26 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The link that opens a task, or `None` when the task id is not valid.
fn link(task: &OpenTask) -> Option<String> {
    if !valid_task_id(&task.task_id) {
        return None;
    }
    let mut url = tauri::Url::parse(&format!("{SCHEME}://open-task")).ok()?;
    url.query_pairs_mut()
        .append_pair("project", &task.project)
        .append_pair("task", &task.task_id);
    Some(url.to_string())
}

/// The task of the first valid link among the arguments of a second start.
pub(crate) fn opened(args: &[String]) -> Option<OpenTask> {
    args.iter().find_map(|arg| {
        let url = tauri::Url::parse(arg).ok()?;
        if url.scheme() != SCHEME || url.host_str() != Some("open-task") {
            return None;
        }
        if !matches!(url.path(), "" | "/") {
            return None;
        }
        let (mut project, mut task) = (None, None);
        for (key, value) in url.query_pairs() {
            match &*key {
                "project" => project = Some(value.into_owned()),
                "task" => task = Some(value.into_owned()),
                _ => {}
            }
        }
        let task_id = task.filter(|id| valid_task_id(id))?;
        Some(OpenTask {
            project: project?,
            task_id,
        })
    })
}

/// The app id the installer sets on the Start menu shortcut. A build that was never
/// installed has no such shortcut, so its notifications do not show.
#[cfg(windows)]
const APP_ID: &str = "dev.kele.mandor";

/// The most `char`s of the goal the notification shows on its first line.
const GOAL_CHARS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub title: &'static str,
    pub line1: String,
    pub line2: String,
}

/// The notice for an ended task, or `None` when the rules do not notify.
/// `approve_mode`: the task's folder has the write mode "Tulis dengan persetujuan".
pub(crate) fn ended(info: &TaskInfo, result: &WorkerResult, approve_mode: bool) -> Option<Notice> {
    if matches!(result.status, RunStatus::Cancelled) {
        return None;
    }
    let from_mcp = info.origin == "mcp";
    let waiting = matches!(
        result.write.as_ref().map(|w| w.state),
        Some(ApplyState::Pending | ApplyState::Conflict)
    );
    let asks = matches!(&result.error, Some(e) if e.kind == ErrorKind::WorkerAsks);
    let title = if asks && !from_mcp {
        tr("An agent needs your answer", "Agen butuh jawabanmu")
    } else if waiting {
        if from_mcp && !approve_mode {
            return None;
        }
        tr(
            "Changes wait for your approval",
            "Perubahan menunggu persetujuanmu",
        )
    } else if from_mcp {
        return None;
    } else {
        match result.status {
            RunStatus::Ok => tr("Task done", "Tugas selesai"),
            RunStatus::Timeout => tr("Task timed out", "Tugas kehabisan waktu"),
            _ => tr("Task failed", "Tugas gagal"),
        }
    };
    Some(notice(title, info, ""))
}

/// The notice for a request that waits for the user's answer in the window.
pub(crate) fn approval(info: &TaskInfo, kind: ApprovalKind) -> Notice {
    let what = match kind {
        ApprovalKind::Command => tr("wants to run a command", "ingin menjalankan perintah"),
        ApprovalKind::FileChange => tr("wants to change files", "ingin mengubah file"),
        ApprovalKind::PaidRun => tr("wants to use a paid API", "ingin memakai API berbayar"),
    };
    notice(
        tr("A task needs your permission", "Tugas butuh izinmu"),
        info,
        &format!(" · {what}"),
    )
}

/// The notice for a task terminal that waits for the user after a turn.
pub(crate) fn held(info: &TaskInfo) -> Notice {
    notice(
        tr("A terminal waits for you", "Terminal menunggumu"),
        info,
        "",
    )
}

/// The notice without the task's goal and folder, for a shared screen. The title stays.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn without_text(notice: Notice) -> Notice {
    Notice {
        title: notice.title,
        line1: tr(
            "Open Mandor to see the task.",
            "Buka Mandor untuk melihat tugasnya.",
        )
        .into(),
        line2: String::new(),
    }
}

/// The notice that a usage limit of a login has reset, so the task can start again.
pub(crate) fn reset(r: &Reminder) -> Notice {
    Notice {
        title: tr("The usage limit has reset", "Batas pemakaian sudah pulih"),
        line1: goal_line(&r.goal),
        line2: format!("{} · {}", r.cli_name, folder_label(&r.project)),
    }
}

/// The notice that the window is closed and Mandor is not: said once.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn beside_the_clock() -> Notice {
    Notice {
        title: tr(
            "Mandor keeps working beside the clock",
            "Mandor tetap bekerja di dekat jam",
        ),
        line1: tr(
            "Your tasks go on. Click its icon there to open the window again.",
            "Tugasmu tetap berjalan. Klik ikonnya di sana untuk membuka jendelanya lagi.",
        )
        .into(),
        line2: String::new(),
    }
}

/// The window was closed while tasks run: says where Mandor is, the first time only.
#[cfg(windows)]
pub(crate) fn still_working(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut config = state.config_mut();
    if config.told_tray || config.settings.mute_notifications || state.engine.is_closing() {
        return;
    }
    config.told_tray = true;
    // Not saved, it is said once more another day.
    let _ = state.save(&config);
    drop(config);
    tauri::async_runtime::spawn_blocking(|| show_toast(&beside_the_clock(), OPEN_LINK));
}

#[cfg(not(windows))]
pub(crate) fn still_working(_app: &AppHandle) {}

fn notice(title: &'static str, info: &TaskInfo, suffix: &str) -> Notice {
    Notice {
        title,
        line1: goal_line(&info.goal),
        line2: format!(
            "{} · {}{suffix}",
            agent_label(info),
            folder_label(&info.project)
        ),
    }
}

/// The first non-blank line of the goal, control characters as spaces, cut to
/// `GOAL_CHARS` with `…` when longer.
fn goal_line(goal: &str) -> String {
    let first = goal.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let spaced: String = first
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let clean = spaced.trim();
    let mut out: String = clean.chars().take(GOAL_CHARS).collect();
    if clean.chars().count() > GOAL_CHARS {
        out.push('…');
    }
    out
}

/// A task from MCP that names a helper has its team's id; one that names a CLI does not.
fn agent_label(info: &TaskInfo) -> String {
    if info.origin == "mcp" && info.team_id.is_empty() {
        tr!("{} via MCP", "{} lewat MCP", mention_label(&info.agent))
    } else if info.origin == "mcp" {
        tr!("@{} via MCP", "@{} lewat MCP", mention_label(&info.agent))
    } else {
        format!("@{}", mention_label(&info.agent))
    }
}

/// The last component of the folder, or the whole path when there is none.
fn folder_label(project: &str) -> String {
    Path::new(project)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| project.to_string())
}

/// Shows the notice unless the main window is in front. See `send` for the rest.
#[cfg(windows)]
pub(crate) fn show(app: &AppHandle, info: &TaskInfo, notice: Notice) {
    if main_window_in_front(app) {
        return;
    }
    let task = OpenTask {
        project: info.project.clone(),
        task_id: info.task_id.clone(),
    };
    send(app, notice, task);
}

#[cfg(not(windows))]
pub(crate) fn show(_app: &AppHandle, _info: &TaskInfo, _notice: Notice) {}

/// Shows the reset notice of a reminder, even when the main window is in front.
#[cfg(windows)]
pub(crate) fn remind(app: &AppHandle, r: &Reminder) {
    let task = OpenTask {
        project: r.project.clone(),
        task_id: r.task_id.clone(),
    };
    send(app, reset(r), task);
}

#[cfg(not(windows))]
pub(crate) fn remind(_app: &AppHandle, _r: &Reminder) {}

/// Shows the notice unless it is muted or the app is closing. The toast is built on a
/// blocking thread; an error is ignored, so a missing notification never disturbs the task.
#[cfg(windows)]
fn send(app: &AppHandle, notice: Notice, task: OpenTask) {
    let state = app.state::<AppState>();
    let config = state.config();
    let muted = config.settings.mute_notifications;
    let hide_text = config.settings.hide_notification_text;
    drop(config);
    if muted || state.engine.is_closing() {
        return;
    }
    let notice = if hide_text {
        without_text(notice)
    } else {
        notice
    };
    tauri::async_runtime::spawn_blocking(move || toast(&notice, task));
}

#[cfg(windows)]
fn main_window_in_front(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|w| {
        matches!(
            (w.is_visible(), w.is_minimized(), w.is_focused()),
            (Ok(true), Ok(false), Ok(true))
        )
    })
}

/// Shows the toast. A click opens the task's `mandor://` link, which starts Mandor or
/// wakes the running one. An error is ignored, as `show` documents.
#[cfg(windows)]
fn toast(notice: &Notice, task: OpenTask) {
    if let Some(link) = link(&task) {
        show_toast(notice, &link);
    }
}

/// The link that opens the window and nothing in it: a second start shows the running one.
#[cfg(windows)]
const OPEN_LINK: &str = "mandor://open";

#[cfg(windows)]
fn show_toast(notice: &Notice, link: &str) {
    let _ = document(notice, link).and_then(|doc| {
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
    });
}

/// The toast XML. The texts are set as text nodes, never formatted into the markup.
#[cfg(windows)]
fn document(notice: &Notice, link: &str) -> windows::core::Result<XmlDocument> {
    const XML: &str = r#"<toast activationType="protocol"><visual><binding template="ToastGeneric"><text/><text/><text/></binding></visual></toast>"#;
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(XML))?;
    doc.DocumentElement()?
        .SetAttribute(&HSTRING::from("launch"), &HSTRING::from(link))?;
    let texts = doc.GetElementsByTagName(&HSTRING::from("text"))?;
    let values = [notice.title, &notice.line1, &notice.line2];
    for (i, value) in values.into_iter().enumerate() {
        texts.Item(i as u32)?.SetInnerText(&HSTRING::from(value))?;
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Phase;
    use mandor_core::result::{ErrorInfo, RESULT_SCHEMA};
    use mandor_core::write::{WRITE_SCHEMA, WriteOutcome};
    use mandor_core::{ApplyMode, AuthMode, CliId, SummarySource, Usage};

    fn info(origin: &'static str) -> TaskInfo {
        TaskInfo {
            task_id: "t1".into(),
            earlier: 0,
            limit_ms: 0,
            ask: None,
            project: r"C:\Users\ana\proyek\mandor".into(),
            team_id: "team".into(),
            agent: "reviewer".into(),
            cli: "claude".into(),
            cli_name: "Claude Code",
            auth: "subscription".into(),
            model: None,
            effort: None,
            provider: None,
            kind: "review".into(),
            goal: "Periksa kode".into(),
            scope: vec![],
            apply: None,
            accept: None,
            phase: Phase::Done,
            result: None,
            origin,
        }
    }

    fn outcome(state: ApplyState) -> WriteOutcome {
        WriteOutcome {
            schema: WRITE_SCHEMA.into(),
            left_out: vec![],
            apply_mode: ApplyMode::Manual,
            state,
            held: None,
            scope: vec![],
            base: "HEAD".into(),
            repo_root: String::new(),
            prefix: String::new(),
            files: vec![],
            accept: None,
            setup: None,
            updated_at: None,
            note: None,
            conflicts: vec![],
            committed: None,
        }
    }

    fn result(status: RunStatus, state: Option<ApplyState>) -> WorkerResult {
        WorkerResult {
            schema: RESULT_SCHEMA.into(),
            task_id: "t1".into(),
            cli: CliId::Claude,
            model: None,
            auth_mode: AuthMode::Subscription,
            status,
            error: None,
            summary: String::new(),
            summary_source: SummarySource::None,
            final_text: None,
            session_id: None,
            files_changed: vec![],
            warnings: vec![],
            usage: Usage::default(),
            usage_by_model: vec![],
            exit: None,
            started_at: String::new(),
            finished_at: String::new(),
            duration_ms: 0,
            write: state.map(outcome),
            route: None,
            attempts: vec![],
            total_cost_usd: None,
            provider: None,
            receipt: None,
        }
    }

    fn question() -> ErrorInfo {
        ErrorInfo {
            kind: ErrorKind::WorkerAsks,
            message: String::new(),
            resets_unix: None,
        }
    }

    fn title(n: Option<Notice>) -> Option<&'static str> {
        n.map(|n| n.title)
    }

    #[test]
    fn approval_notifies_both_origins() {
        for origin in ["app", "mcp"] {
            let n = approval(&info(origin), ApprovalKind::Command);
            assert_eq!(n.title, "A task needs your permission");
        }
        let app = approval(&info("app"), ApprovalKind::Command);
        assert_eq!(app.line2, "@reviewer · mandor · wants to run a command");
        let mut task = info("mcp");
        task.agent = "claude".into();
        task.team_id = String::new();
        let mcp = approval(&task, ApprovalKind::FileChange);
        assert_eq!(mcp.line2, "claude via MCP · mandor · wants to change files");
    }

    #[test]
    fn a_task_from_mcp_names_the_helper_or_the_cli() {
        let mut task = info("mcp");
        task.agent = "reviewer2".into();
        assert_eq!(agent_label(&task), "@reviewer2 via MCP");
        task.agent = "codex".into();
        task.team_id = String::new();
        assert_eq!(agent_label(&task), "codex via MCP");
    }

    #[test]
    fn changes_waiting_notify_from_window_and_from_mcp_only_in_approve_mode() {
        for state in [ApplyState::Pending, ApplyState::Conflict] {
            let r = result(RunStatus::Ok, Some(state));
            let t = Some("Changes wait for your approval");
            assert_eq!(title(ended(&info("app"), &r, false)), t);
            assert_eq!(title(ended(&info("app"), &r, true)), t);
            assert_eq!(title(ended(&info("mcp"), &r, false)), None);
            assert_eq!(title(ended(&info("mcp"), &r, true)), t);
        }
    }

    #[test]
    fn ok_notifies_window_only() {
        let r = result(RunStatus::Ok, None);
        assert_eq!(title(ended(&info("app"), &r, false)), Some("Task done"));
        assert_eq!(title(ended(&info("mcp"), &r, true)), None);
        let applied = result(RunStatus::Ok, Some(ApplyState::Applied));
        assert_eq!(
            title(ended(&info("app"), &applied, false)),
            Some("Task done")
        );
        assert_eq!(title(ended(&info("mcp"), &applied, true)), None);
    }

    #[test]
    fn failures_notify_window_only() {
        let cases = [
            (RunStatus::Failed, "Task failed"),
            (RunStatus::Timeout, "Task timed out"),
            (RunStatus::Denied, "Task failed"),
            (RunStatus::Unavailable, "Task failed"),
        ];
        for (status, t) in cases {
            let r = result(status, None);
            assert_eq!(title(ended(&info("app"), &r, false)), Some(t));
            assert_eq!(title(ended(&info("mcp"), &r, true)), None);
        }
    }

    #[test]
    fn a_question_is_no_failure_and_goes_before_the_changes_that_wait() {
        for state in [None, Some(ApplyState::Pending)] {
            let mut r = result(RunStatus::Failed, state);
            r.error = Some(question());
            assert_eq!(
                title(ended(&info("app"), &r, true)),
                Some("An agent needs your answer")
            );
        }
        // The main agent answers the questions of its own tasks.
        let mut r = result(RunStatus::Failed, None);
        r.error = Some(question());
        assert_eq!(title(ended(&info("mcp"), &r, true)), None);
    }

    #[test]
    fn cancelled_never_notifies() {
        for state in [None, Some(ApplyState::Pending), Some(ApplyState::Conflict)] {
            let r = result(RunStatus::Cancelled, state);
            assert_eq!(title(ended(&info("app"), &r, true)), None);
            assert_eq!(title(ended(&info("mcp"), &r, true)), None);
        }
    }

    #[test]
    fn changes_row_wins_over_ok_and_failures() {
        let ok = result(RunStatus::Ok, Some(ApplyState::Pending));
        let failed = result(RunStatus::Failed, Some(ApplyState::Pending));
        let timeout = result(RunStatus::Timeout, Some(ApplyState::Pending));
        for r in [ok, failed, timeout] {
            assert_eq!(
                title(ended(&info("app"), &r, false)),
                Some("Changes wait for your approval")
            );
        }
    }

    #[test]
    fn goal_line_skips_blank_lines_and_replaces_control_characters() {
        let mut t = info("app");
        t.goal = "\n  \n\tPeriksa\u{7}kode\nbaris kedua".into();
        assert_eq!(approval(&t, ApprovalKind::Command).line1, "Periksa kode");
    }

    #[test]
    fn long_goal_is_cut_to_100_chars_with_an_ellipsis() {
        let mut t = info("app");
        t.goal = "é".repeat(101);
        let n = approval(&t, ApprovalKind::Command);
        assert_eq!(n.line1, format!("{}…", "é".repeat(100)));
    }

    #[test]
    fn goal_of_exactly_100_chars_is_not_cut() {
        let mut t = info("app");
        t.goal = "é".repeat(100);
        let n = approval(&t, ApprovalKind::Command);
        assert_eq!(n.line1, "é".repeat(100));
    }

    #[test]
    fn folder_is_the_last_component() {
        assert_eq!(folder_label(r"C:\Users\ana\proyek\mandor"), "mandor");
        assert_eq!(folder_label("/home/ana/mandor/"), "mandor");
        assert_eq!(folder_label("C:\\"), "C:\\");
    }

    fn open_task(project: &str, task_id: &str) -> OpenTask {
        OpenTask {
            project: project.into(),
            task_id: task_id.into(),
        }
    }

    fn raw_link(project: &str, task: &str) -> String {
        format!("mandor://open-task?project={project}&task={task}")
    }

    #[test]
    fn opened_returns_what_link_got() {
        let id = "abcdefghijklmnopqrstuvwxyz";
        let task = open_task(r"C:\Proyek saya\a&b+c%20é", id);
        let url = link(&task).unwrap();
        let args = vec!["--flag".to_string(), "x".to_string(), url];
        assert_eq!(opened(&args), Some(task));
    }

    #[test]
    fn link_with_slash_before_query_parses() {
        let id = "abcdefghijklmnopqrstuvwxyz";
        let args = vec![format!("mandor://open-task/?project=C%3A%5Cx&task={id}")];
        assert_eq!(opened(&args), Some(open_task(r"C:\x", id)));
    }

    #[test]
    fn opened_rejects_other_links() {
        let id = "abcdefghijklmnopqrstuvwxyz";
        let rejected = [
            format!("other://open-task?project=p&task={id}"),
            format!("mandor://other?project=p&task={id}"),
            format!("mandor://open-task?task={id}"),
            "mandor://open-task?project=p".to_string(),
            raw_link("p", r"..\..\x"),
            raw_link("p", &"a".repeat(25)),
            raw_link("p", &"a".repeat(27)),
        ];
        for url in rejected {
            assert_eq!(opened(std::slice::from_ref(&url)), None, "{url}");
        }
    }

    #[test]
    fn without_text_keeps_only_the_title() {
        let mut t = info("app");
        t.goal = "Periksa kode".into();
        let n = without_text(approval(&t, ApprovalKind::Command));
        assert_eq!(n.title, "A task needs your permission");
        assert_eq!(
            n.line1,
            tr(
                "Open Mandor to see the task.",
                "Buka Mandor untuk melihat tugasnya."
            )
        );
        assert_eq!(n.line2, "");
        assert!(!n.line1.contains("Periksa") && !n.line1.contains("mandor"));
    }

    #[test]
    fn reset_names_the_goal_the_cli_and_the_folder() {
        let r = Reminder {
            task_id: "t1".into(),
            project: r"C:\Users\ana\proyek\mandor".into(),
            goal: "Periksa kode\nlagi".into(),
            cli_name: "Claude Code",
            resets_unix: 0,
        };
        let n = reset(&r);
        assert_eq!(n.title, "The usage limit has reset");
        assert_eq!(n.line1, "Periksa kode");
        assert_eq!(n.line2, "Claude Code · mandor");
    }

    #[cfg(windows)]
    #[test]
    fn document_keeps_text_and_holds_protocol_and_link() {
        let notice = Notice {
            title: "Tugas selesai",
            line1: r#"<b>&""#.into(),
            line2: "agen · mandor".into(),
        };
        let link = raw_link("p", "abcdefghijklmnopqrstuvwxyz");
        let doc = document(&notice, &link).unwrap();
        let root = doc.DocumentElement().unwrap();
        assert_eq!(
            root.GetAttribute(&HSTRING::from("activationType")).unwrap(),
            "protocol"
        );
        assert_eq!(root.GetAttribute(&HSTRING::from("launch")).unwrap(), link);
        let texts = doc.GetElementsByTagName(&HSTRING::from("text")).unwrap();
        let line1 = texts.Item(1).unwrap().InnerText().unwrap();
        assert_eq!(line1, r#"<b>&""#);
    }
}
