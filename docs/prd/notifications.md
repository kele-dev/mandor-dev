# PRD: Windows notifications (v0.4, part 2)

Branch: `feat/notifications`, stacked on `feat/mcp-pipe` (4d4b158). Own pull request after part 1.

## Goal

When the Mandor window is not in front, a Windows notification tells the user that a task
needs them or has ended. A click opens the window at that task.

## Non-goals

- No buttons on the notification. An approval is answered in the window, where the full
  command is visible.
- No notification for updates, terminal sessions, queued or started tasks.
- No notification outside Windows, no grouping, no history, no sound setting (Windows has one).

## Decisions

- Library: `tauri-winrt-notification` 0.9 directly. The official Tauri plugin does not report
  clicks on desktop. The library uses `windows` 0.62, already in `Cargo.lock`, and sets text
  through the XML DOM, so task text cannot inject markup.
- App id `dev.kele.mandor`: Tauri's NSIS installer sets it on the Start menu shortcut
  (checked on an installed 0.4.0). A build that was never installed shows nothing; that is fine.
- Tasks from MCP: the main CLI already gets their results, so a fan-out must not flood the
  user. They notify only when the user must act: an approval request, or changes that wait in a
  folder with the write mode "Tulis dengan persetujuan".
- The command of an approval request is never in the notification (it may hold a secret and
  notifications show on the lock screen).
- The setting is stored as `mute_notifications` (default false), so an old `app.json` means "on".

## Rules

| Event | Task from the window | Task from MCP |
| --- | --- | --- |
| Approval request | notify | notify |
| Ended, changes `Pending` or `Conflict` | notify | only when the folder's mode is Approve |
| Ended `Ok` otherwise | notify | no |
| Ended `Failed`, `Timeout`, `Denied`, `Unavailable` | notify | no |
| Ended `Cancelled` | no | no |

Never: while the main window is visible, not minimized and focused; while `mute_notifications`
is on; while the app is closing. For an ended task the "changes" row wins over the status rows,
except for `Cancelled`.

## Text

- Title: approval `Tugas butuh izinmu`; changes `Perubahan menunggu persetujuanmu`; ok
  `Tugas selesai`; timeout `Tugas kehabisan waktu`; other failures `Tugas gagal`.
- Line 1: the goal: its first non-blank line, every control character replaced by a space,
  trimmed, at most 100 characters (`char`s), then `…` when cut.
- Line 2: `<agent> · <folder>`; for an approval `<agent> · <folder> · ingin menjalankan perintah`
  or `… · ingin mengubah file`. `<agent>` is `@reviewer` for the window's tasks and
  `<cli> lewat MCP` (for example `claude lewat MCP`) for MCP. `<folder>` is the last component of `TaskInfo.project` (the whole
  path when there is none).

## Task A: Rust side

Files: `app/src-tauri/src/notify.rs` (new), `lib.rs`, `engine.rs`, `config.rs`,
`app/src-tauri/Cargo.toml` (and the `Cargo.lock` lines that follow from it).

```rust
// notify.rs
pub(crate) const EVENT_OPEN_TASK: &str = "mandor://open-task";
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice { pub title: &'static str, pub line1: String, pub line2: String }
/// `approve_mode`: the task's folder has the write mode Approve.
pub(crate) fn ended(info: &TaskInfo, result: &WorkerResult, approve_mode: bool) -> Option<Notice>;
pub(crate) fn approval(info: &TaskInfo, kind: ApprovalKind) -> Notice;
/// Shows it unless muted, closing or the window is in front.
pub(crate) fn show(app: &AppHandle, info: &TaskInfo, notice: Notice);
```

- `ended` and `approval` are pure and hold all rules but the "Never" line.
- `show` checks the "Never" line, then builds and shows the toast in
  `tauri::async_runtime::spawn_blocking` (the library blocks). An error is ignored: a missing
  notification must not disturb a task. The click handler calls `crate::show_main_window` and
  emits `EVENT_OPEN_TASK` with `{ "project": …, "task_id": … }`.
- The dependency goes under `[target.'cfg(windows)'.dependencies]`; outside Windows `show` does
  nothing. Follow `mod mcp` for the `dead_code` attribute.
- `Engine::finish` calls `ended` after the task left the live tasks and the counts were
  published; `approve_mode` comes from the entry of `config().projects` whose `path` equals
  `info.project`. `Engine::step` calls `approval` on `AgentEvent::ApprovalRequest`. No lock
  (`live` or `config`) is held while `show` runs.
- `Settings` gets `pub mute_notifications: bool` with a doc comment.

Tests in `notify.rs` (no toast is shown): every cell of the rules table; the changes row wins
over `Ok` and `Failed`; goal with leading blank lines, a control character, and 101 `é` cut to
100 plus `…`; exactly 100 stays; labels for both origins; the approval text never contains the
command. In `config.rs`: an `app.json` without the field loads as `false`.

## Task B: window and docs

Files: `app/src/lib/api.ts`, `store.svelte.ts`, `Settings.svelte`, `README.md`, `CHANGELOG.md`.

- `Settings.mute_notifications: boolean` in `api.ts`.
- `store.svelte.ts`: listen to `mandor://open-task` next to the other listeners. When the
  project is in `projects`: `centerTab = "chat"`, then `selectTask(project, task_id)`.
  Otherwise `setPanel(true, "workers")`.
- `Settings.svelte`, section "Jendela dan tray": a checkbox `Tampilkan notifikasi Windows saat
  jendela tidak di depan`, checked when `mute_notifications` is false; below it one muted line:
  `Mandor memberi tahu saat tugas butuh izin, perubahan menunggu persetujuanmu, atau tugas
  selesai. Tugas lewat MCP hanya memberi tahu kalau butuh kamu.`
- README: a **Notifications** bullet after **Tray**; the roadmap and status rows. CHANGELOG
  `Unreleased` > Added.

## Acceptance (main session)

- fmt, clippy `-D warnings`, all workspace tests, `npm run check`.
- Real app with temporary data: window hidden, a task ends, the notification is in the Windows
  history of `dev.kele.mandor` with the right text; none when muted or for an MCP review.

## Risks

- Focus Assist or a Windows setting can hide notifications; Mandor cannot see that.
- A click after Mandor has quit does not open the task.

## Task C: the click (replaces the click handler of Task A)

Seen with a real click from the notification center: the in-process `Activated` handler never
ran. Windows started the exe from the Start menu shortcut and single-instance only showed the
window. Decision: the toast carries a `mandor://` link (`activationType="protocol"`). Windows
starts the exe with the link, single-instance hands the arguments to the running app. Rejected:
a COM activator (`ToastActivatorCLSID`), much more code for the same result.

- Link: `mandor://open-task?project=<path>&task=<id>`, built and parsed with `tauri::Url`.
- The scheme is registered and removed by Tauri's NSIS installer, from
  `plugins.deep-link.desktop.schemes` in `tauri.conf.json`. The deep-link plugin itself is not
  needed.
- `tauri-winrt-notification` cannot set `activationType`; it is replaced by `windows` 0.62
  (already in `Cargo.lock`), with text set through the XML DOM.
- Trust boundary: any program or web page can open such a link. It only shows the window and
  selects a task. The task id must be 26 ASCII letters or digits (it becomes part of a path);
  the project must equal a path in the folder list, which the window already checks.
- Limit, as before: a click after Mandor has quit starts Mandor but does not open the task.

```rust
// notify.rs
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct OpenTask { pub project: String, pub task_id: String }
fn link(task: &OpenTask) -> Option<String>;
/// The task of the first valid link among the arguments of a second start.
pub(crate) fn opened(args: &[String]) -> Option<OpenTask>;
#[cfg(windows)]
fn document(notice: &Notice, link: &str) -> windows::core::Result<XmlDocument>;
```

Tests: `opened` returns what `link` got for the project `C:\Proyek saya\a&b+c%20é` (with other
arguments before it); a link with `/` before `?` parses too; `None` for another scheme, another
host, a missing field, and the task ids `..\..\x`, 25 and 27 letters; `document` keeps
`<b>&"` of a goal as text and holds the protocol activation and the link.
