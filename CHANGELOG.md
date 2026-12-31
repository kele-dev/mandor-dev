# Changelog

## Unreleased

## 0.1.1 - 2026-12-31

### Changed

- When an agent stops with a question, the task says **Needs your answer** in amber and counts with what waits for you: in the
  sidebar, for **F8**, on the taskbar and in the notification. Before, it said **Failed**. What you type then answers it, and the
  agent goes on where it stopped. In `result.json` such a task has the error kind `worker_asks`; `worker_blocked` is left for an
  agent that reports a failure.
- The top bar names the folder and its team only. It kept the title of a task that you had opened long before.
- The sidebar shows only what you have to see: tasks that wait for you, run, failed, or ended while you did not look. The others
  are one line, **History**, with **Archived** in it.
- Changes that are applied take one line: the file, its lines, **Undo** and **Open diff**; **Save to Git** and **Send to GitHub** are
  under **⋯**. The full card is for changes that ask something, such as those that wait or whose check failed.
- After the first change in a folder, Mandor asks once whether to run the check that the project names itself, such as `npm test`,
  `cargo test` or `go test ./...`. Nothing runs before you say yes. The examples in **Folder settings** say that they are examples.
- **Send when it is done**: when an agent still writes in the folder, a line under the message box says that a reader would only see
  the folder as it is now. The message then waits for that task, also in the queue after an edit, and does not start when that
  task fails or is stopped.
- The numbered points of a **@reviewer** or **@security** have a box each. **Ask @coder to fix 2** puts the picked ones in the message box.
- Select words in an answer and press **Ask about this**: they go into the message box as a quote.
- Files open in your editor, at the line: right-click a file name in an answer, a card or a diff, or press it with **Ctrl**. Mandor
  finds VS Code, Cursor, Windsurf, Zed, Sublime Text and Notepad++; **Settings** has the choice.
- A diff starts with what may be wrong: files outside the chosen part and tests that lost lines, then the code, other tests,
  documentation and lock files.
- The same change in three files or more is read once: one file stands for the others, **Seen all** marks them together, and the
  files that differ by themselves come first. The changed lines must be the same to the letter.
- A press on a file of a card goes to that file in the diff, also when the panel was still closed.
- **Quick task from any program**: a shortcut opens a small box over whatever you work in. Write a task, press Enter, and the box is gone;
  the task goes to the folder and agent of the last one, with the same rules and queue as in the window. It is off until you pick a
  shortcut in **Settings**, and works while Mandor is open or beside the clock.
- The time of a task no longer counts how long it waited in the queue.
- On a card, a folder with a single file takes one line with it: `src/cart.js`.
- **Settings** starts with the programs and keys that a team uses or that are there. The others are under **Other programs** and
  **Other providers**.
- A new folder lists only the agents that still need something, with **Sign in**, **Install** or **Open Settings**. When all are
  ready there is no list.
- A new team is three choices: the main agent, who writes and who checks. Each list has only logins that the providers' terms
  allow, with those that are ready on this computer first. The nine templates are under **Start from an example**, and **Set up in
  detail** opens the editor.

- A message that Mandor wrote on a press of yours, such as **Ask @coder to adapt it**, is one grey line. A press shows the words the
  agent got.
- The choices under the message box are short enough to read in full in a small window: **Write automatically**, **Ask before paid
  work**. The open list still says all of it. Where the room is short the model of the agent moves into the tooltip of its name.
- A permission is asked once, on its card. The line above it no longer repeats the question and counts the steps so far.
- When one file changed, its added and removed lines are said once, beside its name.
- One word for each thing in both languages, and plain words for "scope", "patch", "worktree", "effort", "provider", "tray"
  and "MCP". The **Workers** page is now **Programs**. Every command has an Indonesian
  name too, and both names always work.
- **Folder settings**: click the folder's name at the top for the changes to files, the costs, the check, setup and picture
  commands, and the time, budget and rounds of each task. The commands stay.
- The message box shows the costs only when you changed them, and stays on one line at every width.
- Verification and the undo list are as wide as the conversation. Verification opens with **Ask @reviewer to check**, has the
  other ways in a menu, and its buttons only show when the team and the settings can use them.
- **F8** puts the next Tab on the buttons of the task that waits. Shift+Tab goes back again, as everywhere; the write mode
  changes with **Ctrl+Shift+M**.
- The sidebar can be dragged from 220 to 400 px and keeps its width. The tooltip of such an edge stands beside it and no
  longer below the window.
- Changes that clash with your folder name the files, and **Ask @coder to adapt it** has the agent merge both versions. When
  Mandor could not read or save the changes, the card says that instead. The warnings of the program are in both languages.
- New and deleted files say so in the list instead of A, M and D.
- **Discard** no longer asks: **Bring back** undoes it, as long as no later task went on with the changes.
- The model picked under the message box is for the next message only. The team changes with **Save to the team**, which names
  the other folders that use it.
- One search instead of two: **Search** at the top of the sidebar opens Ctrl+K. A line of an answer there has no `**` signs.
- The name and logo of Mandor are only in the title bar of the window, no longer a second time right below it.
- The logos of the programs all have the color of the text.
- An API key is named after its provider, with the variable beside it.
- **About** shows the five newest things; all changes are in a fold below. **Usage** shows the total, the days and the models;
  the largest tasks and the scorecard are folded, and columns without a value are gone.
- Said only when it matters: the folder of a permission card when it is another one, the time limit when 5 minutes or less are
  left. The tokens of today are on the page Usage only.

- While an agent changes waiting changes again (**Ask for a fix**, **Ask @coder to adapt it**, comments, a verification), the card
  says so in grey, its question is gone, and F8 and the number at the bottom leave it out. It waits for you again when that
  task fails or is stopped, also after a restart. The old version can still be applied: the new changes then hold only what came
  after it.
- The answer of a command stands above the message box, one at a time, with a button to close it, and goes with the next
  message. Before, they piled up under new tasks.
- While the Diff panel shows the changes of a task, its card is one line and the buttons are only in the panel.
- `/` lists the nine commands used often, one line each. A letter after it and Ctrl+K still find all of them.
- A task that goes on with the changes of another is called after that one: "Fix: discounts".
- **Folder settings**: a value that cannot be kept has a red edge and its own reason in red. **Rounds** takes 1 for no other try.
- In **Verification** the white button is the one that sends what you wrote. The line above the undo list is no longer cut off.

- A folder without Git, or without a first commit, says so above the message box, before a task fails. **Set up Git** makes both
  after your yes: without files that look like secrets and without installed packages, and with a `.gitignore` when there is none.
- The icon in the taskbar of Windows has the number of tasks that wait for you, the same as the bottom line.
- In **write automatically** a task without an @path is sent at once: **Undo** takes all of it back.
- In **read only** a task for an agent that writes is not sent, and the message box says why, with a button to change the mode.
  Before, Mandor asked for permission and then refused.
- An agent whose program has no login has **Sign in** in the setup of the team. It runs the program's own sign-in in a small
  terminal where you type; Mandor never sees your password.
- Every failure says in plain words what happened and has one step on, such as the page that solves it. The program's own
  message is folded below it.
- The buttons for picked files stay in view at the end of a long list, and in a low window **F8** scrolls to the buttons
  and not to the top of the task.
- The programs of this computer are the first section of **Settings**, above their API keys, and no page of their own.
- The right panel has two tabs, **Diff** and **Notes**. **Running** is gone: the sidebar shows every task with **Stop** under the
  right mouse button, also those that a main agent started in a folder that is not in the list.
- `/help` and **Ctrl+/** show all keys and signs in two short columns.
- **Ctrl+Up** and **Ctrl+Down** go from one of your messages to the next. **Page Up** and **Page Down** scroll the conversation from
  the message box.
- What you type after a click in the conversation goes to the message box.
- **Save to Git** on a card whose changes are applied: a commit with only the files of that task and a message that you can
  change. It names files that also hold other changes, leaves what you staged alone, runs the checks your project has for a
  commit, and sends nothing. After an undo it can take the changes out of Git again too.
- The conversation names the days, and a finished task of an earlier day is one line: your message and the start of the
  answer. A press opens it. What failed or waits for you stays open.
- When you come back to the window, one line says what happened: "While you were away: 3 done, 1 failed, 1 waiting". A press
  goes to the task that matters most. It comes from Mandor's own records and asks no agent.
- Lock files such as `package-lock.json` are folded in the diff, with the number of their lines.
- **Try it** on a card runs your app with the waiting changes in a separate copy, with the command that you write under **Try** in the
  folder settings, such as `npm run dev`. It opens the address that the app names, and ends when you stop it.
- **Send to GitHub** on a card that is saved in Git. It names the repo, the branch and every commit first, and sends only those after
  your press. It never forces: newer commits on GitHub are taken in first, and a clash changes nothing. The card then says "on GitHub".
- **3 not saved in Git** at the bottom saves the changes of several tasks at once, one commit for each. A folded task and the
  sidebar say it too.
- **Usage** shows how much of your Codex subscription is used and when it starts again, as Codex itself says it. The message box
  says it above 80 percent.
- **Ctrl+F** finds words in the conversation, also in folded tasks. **Enter** goes on to the next place.
- A long message, such as a log that you pasted, shows its first lines. The agent gets all of it.
- The shield at the top is gone: **Verify** is on the card and in Ctrl+K. **About** is the last section of **Settings**.
- A failed task of an earlier day is one line with its cause, once you have seen it.

### Fixed

- **Not saved in Git** no longer counts tasks that you committed yourself, and a commit takes the name of the task that changed its
  files last, not of an old one.
- A task that ended because Mandor closed says that, with **Edit and send again**. A message that never got its turn is
  "Not started" and not "Failed".
- After an agent adapted changes that clash, the old card no longer waits for you. It is one line that leads to the new one.
- A clash with your folder is told once on its card, and not in a warning over it as well.
- More messages of the engine are in Indonesian: how a program stopped, a folder that cannot be used, and steps of a role that an
  answer leaves out. That the program stopped is left out where it gave a cause.
- A conversation opens at its last message, at once. After the **Terminal** tab it stood at its top, a press on the open folder did
  nothing, and pictures or code that got their height later left it short of the end.
- A folder that belongs to another account of the computer is no longer called a folder without Git. The line above the message box
  says what is wrong and lets you trust the folder. The other reasons of Git stand there as well.
- When only the program knows why a task failed, its words stand in the red box, not a general sentence.
- After an undo of something that is in a commit, **Save to Git** is the white button and not **Apply**.
- A task that writes no longer fails with "git could not take a snapshot of your uncommitted changes: unknown error" when a file was
  saved again without a change just before it.
- The same fix can no longer be asked for twice.
- The first diff no longer holds up the window: its colors are made in a thread of their own.
- The arrow to the newest message stands beside the conversation and no longer covers a button.
- Red, blue and purple text in the terminals and the install window is light enough to read (4.5:1).
- A diff of many files opens in less than half the time and scrolls without a hitch: only the part in sight is drawn.
- In the smallest window all three buttons of a permission in the **Terminal** tab are in view.
- **Esc** no longer stops a task from anywhere: it closes what is open, empties the search, and stops the newest task only
  when pressed twice in the message box, which says so first. Esc twice no longer opens the undo list; `/undo` does.
- A double click on **Apply** no longer undoes the changes right away: **Undo** stands at the other end, and a click within
  half a second after an action does not count.
- When the check failed, the main button is **Ask for a fix**, which sends the agent back to its own changes with the end of
  the check's output. **Apply** asks first.
- `/clear` asks first and says how many tasks go. They move to **Archived**; what runs, waits for you or failed unseen stays.
- A failed task stays on top of the sidebar until you have seen it, the archive does not take it before, and the fold says
  how many failed. A stopped task has a grey mark.
- Short times in Indonesian are written out ("1 hari", "2 mnt 14 dtk") instead of "1h" and "2m 14d".
- In a new folder the first letters go to the message box. They went to an example before.
- A permission card in a terminal shows the whole reason, and the log above it gets smaller.
- **Failed** stands at the edge of its card, the numbers in the Diff panel come in the order of the card (+ then -), and the
  lines that did not change are the quietest.
- The first screen said that Mandor writes nothing into your folder. It now says what
  happens to the changes and where you choose that.
- A message to the main agent has a way on: **Open the Terminal** and **Copy the message**. Mandor still never types there.
- One word for one thing: **Stop** ends a task, **Go back** closes a question. "Cancel" meant both.
- The message box says when the agent is not installed, not signed in or not ready, with a button to sign in. A new folder
  suggests to look again first when a program of the team is missing.
- The answers and the changes of older tasks stay, with **Undo**. Before, only the 200 newest tasks of all folders kept them, and
  an older one showed its question alone. Beyond 200 only the logs go now; the rest stays for 6,000 tasks.
- A message is no longer sent twice when the storage of the window is full: the box is empty as soon as the task runs. Long
  messages now take little room there, and are read again in full when the folder opens.
- Changes that wait for you stay in the conversation, also after 200 newer tasks in the folder. So do tasks that still run.
- A task that cannot be shown says so on its own card. Before, it kept the whole conversation at "Loading".
- The time that the computer sleeps, such as with the lid closed, does not count for the time limits of a task. It was stopped as
  "no output for too long" right after waking up.
- Teams, folders and settings are no longer lost when their file is locked by another program or damaged: Mandor keeps a second
  copy and goes on with that.
- A 31st folder no longer pushes the oldest one out of the list with its team, notes and write mode.
- **Forget folder** first asks to stop the tasks that still run or wait there. They went on changing files, with no way left to undo
  it. The question names everything that goes.
- A message that starts with `/` and is no command, such as a path, stays in the box. It was gone.
- The search for the task that broke the check also finds it when the check was red earlier: it stops at the newest state that passes.
- A task that writes says in plain words when a merge in Git is not finished, with the file to solve and the two ways on.
- A task that writes starts its end faster in a large folder: Git no longer looks at every file for a comparison that such a
  task never makes.
- When changes clash with your folder, Mandor names the files at once, also with a thousand files. It asked Git about each one.
- A crash or a power cut in the middle of saving no longer leaves half a record of a task, and no longer blocks **Apply** and
  **Undo** for minutes.
- A damaged list of tasks (`state.db`) is set aside as `state.db.broken1` and a new one starts. Answers and changes stay; only
  the usage counts from zero.
- A check command that prints without end no longer fills the disk or the memory. Its last lines still say what went wrong. The
  log of the MCP server starts anew at 5 MB.
- An API key in a message goes to the agent and is hidden in everything Mandor keeps, with a warning beside the answer. What
  earlier versions kept is cleaned once at the start.
- The window no longer waits while Mandor removes the private copies that a crash left.
- `mandor run` and `mandor mcp` stop their agents when the terminal closes or the system ends them, not only on Ctrl+C.
- **Ask before paid work** asks on the card of the task, no longer in a separate dialog that could stand behind the window. The
  task says that it waits, the sidebar and a notification too, and the question goes when the task is stopped.
- `/check`, `/setup` and `/picture` keep the command letter by letter: two spaces in quotes stayed only one.
- **Ctrl+Shift+M** works everywhere in the conversation, as the help says, not only in the message box.
- A task that you stop before its agent started says so, instead of speaking of output that is kept.
- A long day opens with its last 50 tasks; the finished ones before them are one line each. With 200 tasks the window takes less
  than half the memory.

### Added

- Messages that still waited when Mandor closed are offered again with one press on **Go on** above the message box. Nothing runs by
  itself, and each keeps its paths, model and pictures.
- A folder that was moved or renamed says so above the message box. **Show where it is** takes its conversation, team, settings and
  waiting changes to the new place.
- The branch a commit goes to stands in grey at the bottom right.
- One Windows notification, the first time you close the window while tasks run: Mandor keeps working beside the clock.
- **Seen** at each file of a diff folds it. The mark goes when an agent changes that file again.
- The card says how many comments on the diff are not sent yet, and sending them is the white button meanwhile. **Ctrl+Enter**
  sends all of them.
- **Pick files** has one box for all files and one per folder, and shows the whole list.
- **Rename** a task with the right mouse button or F2 in the sidebar.
- A web address in an answer or the install window shows itself in full after a click, with **Copy** and **Open in the browser**.
- **Install** for Claude Code, Codex and Antigravity: at the first start, in the team, on the page Programs and at the message
  box. It shows the command of the maker, runs it after your click in a terminal you see, asks for no admin rights and
  leaves the login to you. OpenCode is not among them, because its installer now brings version 2 and Mandor works with
  version 1.
- A CLI that was installed while Mandor is open is found without a restart, also in `%USERPROFILE%\.local\bin`, where
  the installer of Claude Code puts it without changing PATH.
- **Size of the text** in Settings, 90 to 125 percent, also with Ctrl and + or -; Ctrl+0 is the usual size.
- **F8**, or the amber words at the bottom, goes to the next task that waits for you, in any folder.
- A task that finished while you looked elsewhere has a dot and a bright title until you open its folder.
- The name of the agent under the message opens its model and effort. Its login and provider stay as the team has them.
- **Edit** on a message that still waits in the queue changes it, and it keeps its place. When the task starts meanwhile, the
  text stays in the box as a new message.
- Comments on a diff: the + beside a line, or a selection of lines, opens a note. **Send to @agent** sends all of them in one
  message, and that agent goes on with its own changes.
- **Pick files** beside **Apply** applies only some of the changed files. The others are written down as not applied, and
  **Apply the rest** takes them later. The check for clashes with your folder is the same, and **Undo** takes back exactly what
  was applied. The window, `mandor result` and the main agent say when the check command did not run on that part by itself; the
  main agent cannot apply what you left out.
- Files dragged onto the window go into the message: a file or folder of the project becomes an `@path` and passes the same
  filter, so what git ignores (such as `.env`) stays out. Pictures (PNG, JPEG, GIF, WebP, at most 5 MB and 8 in a message)
  go along themselves, also from outside the project or with Ctrl+V, to Codex, Claude Code and OpenCode. Antigravity and omp
  get none, and the window says so.
- Ctrl+K also searches the text of the answers, from 3 characters.
- **Ctrl+K** goes to any task (also an archived one), folder, agent, page or command from one field. A command only goes into the
  message box; nothing runs by itself. In a terminal the key stays with the program that runs there.
- The size of the letters in the terminals and worker panels: in Settings, or with Ctrl and the mouse
  wheel in the Terminal tab.
- Finished tasks older than 7 days move to **Archived** in the sidebar. Nothing is deleted, the search
  still finds them, and a task that waits for you or has changes to apply always stays. Settings
  changes the days; the right mouse button archives a task or brings it back.
- The model of an agent is chosen from the list of its CLI, or typed with **Other name…**. The button
  in the head of a helper's terminal changes its model and effort from the next task on.
- A task that writes finds the `node_modules` of an earlier task of the same project when the
  package files are the same, so it does not have to install again. At most 3 are kept.
- A menu on the right mouse button (also Shift+F10 and the menu key) for a task and a folder in the
  sidebar: open it, open its diff, copy its text or path, fold, cancel or forget. The menu of the
  browser, whose Refresh reloaded the window, now only shows on text fields, selected text, links
  and terminals.
- Every agent shares one context: tasks from the main agent now take the same earlier tasks along as
  those from the conversation, `/new` starts a new topic for both, and the main agent can read them
  with `mandor_context`.
- Shared notes per folder for the goal, decisions and limits (at most 1,000 characters each, 4,000
  in all): you write them in the new **Notes** tab or with `/notes`, the main agent adds one with
  `mandor_note`. Every task gets them, also at other providers, except the window's blind checks
  and reviews; `/new` keeps them. Tasks are also told to read the folder's `AGENTS.md` and
  `CLAUDE.md`.
- **Works in a terminal**, an option for Codex helpers with the subscription login: their tasks run
  in Codex's own screen in the agent's tile, you can type in it, and the result goes out 10 seconds
  after Codex is done or when you send it. The tile waits with a typed text until a task comes.
- **Works in a terminal** for Antigravity helpers with their own login, and for OpenCode and omp helpers
  with an API key: they read files in the program's own screen, without writing files, shell commands
  or MCP tools. Antigravity signs in with the button in the tile. The key stays in the program's
  environment, and Mandor does not count what such a turn costs.
- An effort per agent, main agent included, next to its model: low, medium, high, xhigh or max.
  Claude Code, Codex, Antigravity and omp take it.
- Development versions now use 0.1.x, starting with 0.1.1. Existing 0.2–0.4 installations
  need a one-time manual switch. See the README before installing.
- An **About** page in the sidebar: what Mandor is, the version you have, what changed in it, and
  updates. It replaces the Update and About parts of Settings.
- A file that a worker says it changed but that is not in its patch is named in a warning on the
  task.
- When the folder's check fails, Mandor runs it once more without the worker's changes. If it
  fails there too, the task says so (new error kind `accept_broken`, exit code 1), the failure
  does not count against the worker, and no stronger worker is tried.
- **Find what broke the check** in the undo list (`/undo`) looks for the applied change with which
  the folder's check started to fail. It works in a private copy; your files stay as they are.
- A login or key that reached a usage or rate limit (new error kind `limit_reached`, exit code 4)
  shows the CLI's own message with the reset time. The worker's record stays clean, and `auto`
  asks another CLI. Before, the limit counted as a failure of the worker, so `auto` moved on to a
  stronger one.
- On Windows the computer does not sleep on its own while a worker, setup command or check runs.
  The screen may still turn off. While a worker waits for your approval, the computer may sleep.
- **Pictures before and after a change** in the Diff tab: set a command with `/picture` that saves
  a PNG, and Mandor runs it in a private copy without and with the task's changes.
- **Find changes the check does not need** in the Diff tab: Mandor runs the folder's check without each
  changed file, one at a time, and names the files whose change the check does not miss.
- **Work until the check passes**: with `/rounds 8` in a folder, or `mandor run --rounds 8`
  with `--accept` and a named `--cli`, a worker goes on with its changes until the folder's
  check passes, at most 8 runs. Mandor runs the check itself after each run. If it changed or
  deleted tests that were there before, a warning names them and says whether the check also
  passes with the old tests. The same goes for a run of `auto` that passes after a failed check.
- The search field in the sidebar also finds tasks by the text of their answers, from 3
  characters.
- Notifications can hide the task and the folder, for a shared screen (Settings).
- A task that stopped at a usage limit with a known reset time gets one Windows reminder per login
  when the limit resets. The task then offers **Edit and send again**; Mandor never reruns it.
- Smart Scope separates reference paths from edit targets and warns on whole-folder writes.
- Spending Guard restricts paid workers before the run and during escalation.
- Review pending changes, request a revision and review the new patch without applying it.
- Blind cross-validation compares a test-only failure with the result after a separate fix.
  Integration rehearsal checks two to four patches together without changing the project.
- Local Agent Scorecard in Usage and `mandor usage --json`: task success, current patch
  outcomes and cost per manual acceptance, with unknown costs kept separate.
- Several terminals per folder (Windows): **+ Terminal** opens another one for the main agent, or
  for a helper that runs Claude Code or Codex, at most 4 side by side. Several of them may use
  the same subscription login.
- A terminal shows what its agent reports about itself (working, waiting for you, done), and the
  **Terminal** tab has a dot for it. Mandor still does not read the screen and types nothing.
- The terminals go on when Mandor is closed, crashes or updates itself, and are back with their
  screen at the next start (Windows x64). They run in herdr-core 0.1.23 (Apache-2.0), which the
  setup program now installs, in a session of Mandor's own. **Quit** asks whether to leave them
  running or to end them. While Mandor is closed, their agents cannot give tasks to workers.
- Four new roles: Planner, UI designer, Debugger and Security auditor. Each role has a procedure
  of six steps, shown in the team editor under "How the Reviewer works". The worker gets the
  procedure in its prompt and must follow it in order. A task outside the role is left out or
  ends as blocked. The worker says which steps it skipped, and Mandor shows that as a warning.
  Mandor enforces reading and writing; the procedure is an instruction, and the warning relies on
  the worker's own report.
- Custom roles: "Custom role..." or "Make my own version" in the team editor makes your own role,
  with a name (called with `@release-manager`), access (reads only or writes files) and one step
  per line (at most 20). Three new team templates: New feature, Bug fix and Before a release.
- An older version of the app cannot read teams that use a new role. It sets `app.json` aside as
  `app.json.broken` and starts without teams, so do not go back to an older version after using one.
- Custom providers with their own base URL in Settings, for helper agents (Claude Code, Codex,
  omp). Three API formats are supported. The address must be https, except on this computer, and
  the key is tied to the address.
- Do not go back to an older version while a helper uses a custom provider. The older version
  does not know the setting, and would run that helper at the official address with your
  official key.
- The main agent in the **Terminal** tab knows the folder's team (Windows). Write "ask @reviewer
  to review the last commit" and the task goes to that agent, with its CLI, model and login,
  and shows in its tile. Nothing has to be set up: the app connects Claude Code or Codex for
  that session only. `mandor_delegate` and `mandor_fanout` have a new field `agent`, and
  `mandor_workers` lists the team. The folder's `/limit` and `/budget` hold for these and all
  other tasks from MCP.
- The app in English or Indonesian. English is the default, also for existing installations.
  Pick the language under `Language / Bahasa`, the first item in **Settings**, or in the
  first-run window; it changes at once. Agent names and slash commands work in both languages
  (`@coder` and `@penulis`, `/use` and `/pakai`). The `mandor` command and `mandor mcp` stay
  English.
- Worker tiles in the **Terminal** tab follow the work: queued or running workers (and tasks
  waiting for approval) get a full read-only tile beside the main agent's terminal, idle
  workers collapse to a one-line strip that opens their tile when clicked, and three or four
  open tiles use two columns when they fit. Tiles show messages, tool calls, the end of shell
  output and changed lines (Codex over `exec` reports only the path of a changed file);
  approvals can be answered and tasks cancelled there, dividers can be dragged or moved with
  the arrow keys, and a narrow window puts the main agent on top. Mandor sends no tool output
  and no changed lines to the main CLI, which still gets the worker's summary, and stores
  nothing new.
- An escalation ladder for `auto`: when a run fails, Mandor tries again by itself, on the same
  worker with the error message, on a worker one tier higher, or on another CLI after a CLI
  error. A named worker still gets one run. `[router] max_runs` in `config.toml` sets the most
  runs (1 to 6, default 6; 1 turns the ladder off).
- `--budget <USD>` for `mandor run` and `budget_usd` over MCP limit what one task may cost,
  across all its runs. Claude Code gets `--max-budget-usd`; other CLIs are stopped when their
  reported usage passes the budget. New error kind `budget_exceeded` (exit code 1).
- Tasks with several runs keep the files of each run in `run-<n>/`. `result.json` has
  `attempts` (one entry per run) and `total_cost_usd` when every run's cost is known.
- The window shows each new run as a step and the worker that has the task now. A finished
  task shows its run count and total cost.
- `state.db`: five nullable columns in `runs` for the runs of a task, added on first start.
  The version stays at 1, so older versions keep working with the file.
- `mandor mcp` forwards tool calls to the running app on Windows. While the app runs, each
  tool call runs in the app: the task shows live in the window as `<cli> via MCP` (in the
  **Workers** tab, and in the conversation when its folder is in the folder list), can be
  cancelled there, and keeps running when the main CLI closes. Without the app, `mandor mcp`
  runs tasks itself as before. No setup and no setting.
- Security for the forwarding: the pipe name is random on each start, remote clients are
  refused, and two secrets in `app-pipe.json` in the data folder are checked by both sides
  before any MCP byte. Forwarding never happens inside a worker or in CI. Accepted limit:
  another process of the same Windows user can read that file and use the pipe.
- The folder's write mode, check and setup commands hold for forwarded tasks, which use the
  app's API keys and settings.
- Windows notifications when the window is not in front: an approval request, changes waiting
  for Apply or Discard, or a task that ends. Tasks from MCP notify only when they need you.
  A click opens the task, through a `mandor://` link the installer registers; such a link can
  only show the window and select a task. Turn it off in **Settings > Window and tray**.
- The Usage page (sidebar, or `/usage`): tokens and each CLI's cost estimate per model,
  CLI, day and task. The status line shows today's tokens.
- `mandor usage [--by model|cli|day|task] [--since today|7d|all|YYYY-MM-DD] [--json]`.
- `usage_by_model` in `result.json`.
- A worker catalog in `config.toml`, with a built-in list when the file is missing. `--cli auto`
  picks the cheapest worker that is ready and fits the kind of task. `mandor config check`
  shows the catalog in use.
- `price` per worker in `config.toml`. It turns the tokens of a run without a reported cost
  (Codex) into USD.
- `route` in `result.json`: which worker `auto` chose, and why.
- Earlier tasks of the conversation go along with a task from the window, `/new` starts a new
  topic.
- A message without `@` goes to the agent picked with `/use`, or to the one the
  conversation is with; the line under the box names the receiver. `@` completes paths of the
  folder.
- Markdown answers with **Copy** for each code block and the whole answer.
- `/limit` and `/budget` set the time and USD limits per folder.
- A template with three terminals on your own subscriptions: Claude Code main agent, and Codex coder
  and Codex reviewer, both working in terminals you can watch and type in.
- **Sign in** on the tile of a helper whose CLI has no saved login. The first two helpers have a
  tile from the start.

### Changed

- **Write with approval** no longer asks before a task without an `@path`: its changes wait for you anyway. **Write
  automatically** still asks, and so does a path that could mean something else.
- A cleaner window. Layers of grey take the place of lines and frames, buttons are 28 px high instead of 40 (24 in bars) and
  mostly quiet words, and the font is Inter. The top bar is one row; how the folder is written and what it may spend stand in
  the message box. A task shows its agent and its answer, and keeps login, model, scope, tokens and steps under **Details**.
- The terminal and each worker are cards of their own, with room between them. Settings, Teams, Workers, Usage and About show their
  rows in rounded boxes with less text.
- A finished task is one line in the sidebar; others have a dot, how long ago, their agent and status.
  A title leaves out the `@paths` the task starts with; the folder stands below it.
- A task that fails says why in one sentence, with the next step beside it: open Settings or Workers, or **Edit and send
  again**, which puts the task back in the message box. The program's own message folds open below.
- The Diff tab has one bar. Two columns, line wrapping and **Find changes the check does not need** are in its **⋯** menu.
- The team editor shows one row per agent, which opens to change it. Workers shows one row per CLI, with the login modes, version
  and path inside. Usage shows runs, total and cost; **Every kind of token** adds the rest.
- A message that is not sent yet is still in the message box after Mandor was closed.
- A button above the message box goes to the newest message when you have scrolled up.
- A conversation shows its shape while it is read, then comes in as one piece. While an agent thinks, a small brain stands
  beside its newest step; while it reads, edits or runs something, the icon of that step.
- An agent that waits for a task has a small moving picture that goes by its role. It can be paused, and stops with the reduced
  motion setting of Windows and while the window is hidden.
- Agents have the logo of their program beside their name, all in one color: Claude Code, Codex, OpenCode and Antigravity.
  omp has two letters. **About** says whose logos they are.
- The main agent leads the team: you give it an order without naming an agent, and it decides which
  agent does what, sends the tasks and reports back. A task holds the complete specification; there
  is no plan file unless you ask for one. An agent that misses a decision asks instead of guessing,
  and the main agent answers with `mandor_reply`, on Codex in the same session. A waiting tile no
  longer tells you to write an agent's name.
- The window shows what is at work: a turning ring beside every text that says something loads and
  in the button whose action runs, a bar while an update downloads, and a slowly breathing ring round
  the dot of a running agent. Lists and menus fade out, pages fade in, and foldable parts have a
  chevron and open smoothly. With reduced motion, everything stands still. Buttons with only an icon
  show their name in a tooltip in the look of the window, also when you reach them with Tab.
- The controls that still looked like the browser's: scrollbars are thin and round; the write mode of
  a folder is a list with all three modes (Shift+Tab still steps through them); tabs, the diff view
  and the time range share one look with a ground that slides, and the last two now work with the
  arrow keys, Home and End. Every tooltip has the look of the window, also for a disabled button, and
  the whole of a cut-off name shows only when it is cut off.
- Every status has a colored dot beside its word: green for ready, installed, done or running, red
  for broken, amber when it waits for you, grey for queued, cancelled or not set. A terminal now
  says in its bar whether it starts, runs, ended or failed.
- The window has the look of the examples on bits-ui.com, in its dark version: neutral black and
  white, rounder corners, small shadows and larger controls. Amber now marks only what waits for you
  and warnings; the primary button, keyboard focus and terminal cursor are white.
- A Team may have several Codex subscription agents, main agent included. Their tasks run one at
  a time.
- First use goes folder, team, task: the first-run window shows what is ready and opens the
  folder picker, a folder without a team suggests one and says which CLI, login or API key is
  missing, an empty conversation offers example tasks, and a folder opened with the picker gets
  the team when there is only one.
- `--cli` is no longer required: `auto` is the default. `worker` is optional in MCP
  (`mandor_delegate`, `mandor_fanout`), with `auto` as the default.
- A task that writes is refused when its git repository keeps its files in another folder
  (`core.worktree`), from the app, the CLI or MCP.
- "Today" is the computer's own day, not UTC, in `mandor workers`, `mandor_workers` and the
  status line.
- Time limits follow the kind of task: reading 15 minutes in all and 5 without output, writing
  60 and 10. Before, 15 minutes and 120 seconds for every kind.
- A task that writes now gets the new files git does not track, except ignored files, likely
  secrets, links and files over the limits, which a warning names (ignored files are not
  named).
- A task counts as orphaned 12 hours past its limit instead of 1 when its owner still seems to
  run.
- The window has a new look (`DESIGN.md`): neutral black, and amber only for what needs you. The
  bar over the conversation fits in one row, "Forget folder" is the × on the folder in the
  sidebar, your teams come before the templates, and templates and API keys are rows. The status
  line shows only what runs and today's tokens; the version is on the **About** page.
- Lists, menus, switches, checkboxes and questions have Mandor's own look and work the same
  everywhere: settings are switches, **+ Terminal** is a menu, and a question before something is
  deleted or allowed opens in the window instead of a box of Windows.
- What folds opens and closes smoothly everywhere, also in the sidebar and in a task, scrollbars are
  drawn by Mandor itself, and a screen reader reads a question before something is deleted as an
  alert. In a long list and in the suggestions for `/` and `@`, the arrow keys bring the
  highlighted line into view.
- The conversation scrolls to a finished result unless you have scrolled up.

### Fixed

- A Codex task started by `mandor run`, `mandor mcp` without the app, or with a custom provider
  could run a refused command again outside its sandbox.
- Run folders are bounded now: worker output and stderr keep at most 16 MiB each, and the
  oldest finished task folders beyond 200 are pruned while active tasks and changes waiting
  for a decision stay. Orphaned worker trees and worktrees left by a crash are cleaned up. A
  process is stopped only when it is still that worker, not when another program has its old id.
- The Windows installer replaces `mandor.exe` through a new file and both installers validate
  `MANDOR_VERSION` before building the GitHub URL; the POSIX installer expands a leading `~`
  and works offline without curl. The Windows and POSIX installers have offline tests in CI.
- The setup program of the app shows its own questions and messages in Indonesian on an
  Indonesian Windows. They were empty before.
- The message box grows with a long prompt, up to eight lines. Before, only typed line breaks
  made it higher.
- A finished task no longer shows Mandor's internal result block beside its steps.
- Third-party notices now include the Rust crates linked into the binaries as well as the
  window's npm packages, and the installer scripts, updater manifest and Node 24 checks run in
  CI. Release tags are filtered consistently, gated by tests and audits, and the app signing
  key is only present in the step that signs the setup program.
- Security: every API key stored in Mandor was in the environment of every agent terminal. A
  terminal now gets the key of its own CLI only, and only with the API key login.
- Security: a project's `.claude/settings.json` could send the API key of a Claude Code
  worker to another server (`ANTHROPIC_BASE_URL`). Workers now read only your own Claude Code
  settings, so a project's settings, its permission rules included, no longer apply to them.
- A task stopped by its time limit now says how long the limit was, and agents that use the
  MCP tools are told that your `/limit` for the folder wins over the time they ask for.
- A Claude Code run's tokens now include its subagents. This applies to new runs; runs
  recorded earlier keep their old numbers.
- A worker's change could be written through a junction or symlink in your folder into
  another folder. Such changes are now held and never applied.
- An update no longer closes the app while a task that started during the download runs.
- A second task could not see a file that an earlier task made and Mandor applied.
- A worker that printed nothing for 120 seconds, for example during a build, was stopped.
- omp 19 refused to start because its file search tool is now called `glob`. Mandor now asks
   for `read,grep,glob`.
- Codex workers on Windows now pass the `unelevated` sandbox. Without it, `codex exec`
   refused every shell command and could not even read a file; the sandbox stays on.
- The output of a failed check no longer contains keys that Mandor knows.
- A Codex app server worker can no longer reach Mandor's MCP server.
- **Faster steps in the Windows app:** every `git` command and worker of the app opened a console
  window of its own, which took about half a second each time. They now start without one.

## 0.4.0 - 2026-12-24

Unduh app Windows: **`mandor-dev_0.4.0_x64-setup.exe`** (di bagian **Assets** di bawah).
File `mandor-cli-*.msi` adalah perintah `mandor` untuk terminal, bukan app-nya.

Kalau Mandor 0.3.1 sudah terpasang, versi ini muncul sebagai notif update di dalam app.

The main agent in the window: Claude Code or Codex runs in a terminal inside Mandor, and
you type in it yourself. The rest of v0.4 (`mandor mcp` over a named pipe, notifications)
comes later.

### Added

- A terminal in the window for the folder's main agent. The **Terminal** tab next to
  **Percakapan** (or Ctrl+`) runs Claude Code or Codex, as the Tim's main agent, in the
  folder in a real pseudo-terminal (ConPTY), and you type in it yourself. Mandor sends it
  only what you type or paste, never presses Enter for you and never reads its screen.
  With a subscription login the CLI's API key variables are left out of the session; with
  an API key login the stored key is passed on. Ctrl+C copies a selection, Ctrl+V pastes,
  **Mulai ulang** starts it again. Closing the window while it runs hides Mandor to the
  tray. xterm.js (MIT) draws it and loads the first time a terminal opens.
- `mandor-term`, the crate behind the panel (`portable-pty`).

## 0.3.1 - 2026-12-23

Unduh app Windows: **`mandor-dev_0.3.1_x64-setup.exe`** (di bagian **Assets** di bawah).
File `mandor-cli-*.msi` adalah perintah `mandor` untuk terminal, bukan app-nya.

Pasang versi ini sendiri sekali (unduh dan jalankan setup.exe di atas). Setelah itu Mandor
memberi tahu dan memasang update berikutnya dari dalam app.

### Fixed

- Update notices now work. 0.3.0 trusted an updater key whose private half is no longer
  available, so no update could ever be signed for it and 0.3.0 shipped without update
  files. 0.3.1 trusts a new updater key (ID `456E839A20BFB999`), and its releases are signed with
  it. Install 0.3.1 by hand once; later versions arrive through **Update sekarang**.
- The App release run now ends in an error when a release has no update files (no
  `TAURI_SIGNING_PRIVATE_KEY` secret), and when the secret's key is not the one the app
  trusts, instead of only a warning. The setup program is still added to the release, and
  re-running the workflow after fixing the secret adds the update files.

## 0.3.0 - 2026-12-23

Unduh app Windows: **`mandor-dev_0.3.0_x64-setup.exe`** (di bagian **Assets** di bawah).
File `mandor-cli-*.msi` adalah perintah `mandor` untuk terminal, bukan app-nya.

Safe writes ("Tulis aman"): the Penulis kode and Penguji roles change code in their own git
worktree, and you apply, discard or undo their changes from a diff. The window gets three
columns, a "file berubah" card and a better diff viewer; Codex can run through
`codex app-server` (opt-in) with approval cards and messages added to a running task;
`mandor.json` and `/setup` prepare the worktree; and Mandor now tells you when a new
version is out. (Update notices start working in 0.3.1; see above.)

### Added

- **Safe writes (Tulis aman)** in the engine, the `mandor` command and the MCP server.
  Tasks of kind `edit` (role Penulis kode) and `test` (role Penguji) run on Claude Code
  (`acceptEdits`) or Codex (`workspace-write` sandbox) in their own git worktree, made from
  `HEAD` or a snapshot of your uncommitted changes. Mandor collects the changes as a patch,
  checks them against the task's path scope, runs your accept command in the worktree, and
  removes the worktree. An edit in `auto` mode is then applied to your files with undo; in
  `manual` mode, after a failed check, outside the scope, or from a test task, the changes
  wait. A change that no longer fits your folder overwrites nothing.
- `mandor run --kind edit|test`, `--scope`, `--accept` and `--apply auto|manual`.
- `mandor diff`, `mandor apply [--force]`, `mandor undo` and `mandor discard`.
- MCP: `mandor_delegate` takes `edit` and `test` with `scope` and `apply`;
  new tools `mandor_fanout` (2 to 4 tasks at once, write scopes must not overlap),
  `mandor_apply` and `mandor_discard`. MCP tasks get no accept command, and undo stays
  with you.
- Tasks that write in the same repository wait for each other when their scopes overlap.
- `write.json`, `changes.patch` and the accept logs in each task's run folder, and a
  `write` part in `result.json`.
- Error kinds `accept_failed` and `out_of_scope` (exit code 1).
- Tim: the roles Penguji and Penulis kode can be used, with Claude Code or Codex, and a
  template with both.
- The desktop app runs the writing roles. Changes show under the task's answer with a diff
  per file and the buttons Terapkan, Buang and Undo, with the accept check's output. `@folder`
  and `@file` in a message to Penulis kode or Penguji become its scope. Each folder has a
  write mode (Shift+Tab or `/izin`): tulis otomatis dengan undo, tulis dengan persetujuan, or
  baca saja. `/cek <command>` sets the folder's check command, `/diff` opens the newest diff,
  and Esc twice or `/undo` lists the changes that can be undone.
- The window has three columns. The sidebar lists each folder's tasks with their status
  (Menunggu kamu, Jalan, Antre, Selesai, Gagal); tasks that wait for you or run stay on top
  and finished ones fold under Selesai. A search box filters the tasks, and Tim, Pekerja and
  Pengaturan moved to the bottom of the sidebar. The conversation sits in the middle at a
  readable width. The right panel shows **Diff** or **Pekerja**, can be resized, and opens
  with Ctrl+J (Ctrl+Shift+D for Diff, Ctrl+T for Pekerja).
- A task that changed files ends with a card: "3 file berubah +71 −2", a compact folder
  tree, the check's result, Terapkan, Buang, Undo and **Buka diff**.
- The diff in the right panel is drawn by `@pierre/diffs` (Apache-2.0): syntax colors for
  26 languages (others as plain text), one or two columns, wrapped lines, and collapsed
  unchanged lines. It loads the first time a diff opens.
- The steps of a task stay folded above its answer under one line, "Bekerja 2m 14d · 5
  langkah", which counts up while the worker runs and shows how long it took afterwards.
- Codex can run through `codex app-server` (opt-in: `MANDOR_CODEX_APP_SERVER=1`, or
  Pengaturan > Codex in the window), a JSON-RPC session instead of one `codex exec` run. In
  API key mode the key goes to Codex over stdin and stays in its memory only, under a
  Mandor-owned `CODEX_HOME`; your own Codex login is never touched. The turn runs with
  approval policy `never` for now.
- Approval cards: a Codex task from the window (through the app server) can ask to go past
  its sandbox. The conversation shows *Butuh izin* with the command and the agent's reason,
  and **Izinkan sekali**, **Izinkan untuk tugas ini** or **Tolak**; the sidebar marks the
  task *Butuh izin*. The task waits without hitting the idle limit. `mandor run` and the MCP
  server still let Codex ask for nothing.
- Ctrl+Enter adds a message to an agent's running task instead of queueing a new one
  (Codex through the app server, `turn/steer`). The message shows under the task as
  *disisipkan*, or *ditolak* with the reason. Enter still queues a new task.
- A setup command for tasks that write: `mandor run --setup "npm ci"`, or `/setup <command>`
  in the app. It runs in the fresh worktree before the worker starts (a worktree has no
  installed packages), with the same environment and limits as the accept check. What it
  makes is not counted as the worker's changes. A failed setup stops the task before the
  worker (`setup_failed`, exit code 1), and its output shows on the card.
- `mandor.json` in a folder can suggest `setup`, `check` and `mode`. The app shows what it
  suggests with **Pakai** and **Abaikan** and uses nothing until you press Pakai; a changed
  file asks again. `mandor run` does not read it.
- `mandor-proc` can write to a worker's stdin while it runs (`run_with_input`), and
  adapters can answer a session protocol (`Decoder::take_writes`).
- `app/public/THIRD_PARTY_NOTICES.txt` lists the licenses of the npm packages in the window
  (`npm run notices`).
- Update notices in the desktop app. Mandor checks the latest GitHub Release when it starts
  and every six hours; when a newer version is out it shows **Mandor x.y.z tersedia** with
  **Update sekarang** (download, check the signature, install with a progress bar, open
  Mandor again) and **Nanti** (hide it until Mandor starts again). **Pengaturan > Update**
  checks on demand. Updating waits while tasks run. Shortcuts, Tim and settings stay.
- The App release workflow signs the setup program and uploads its `.sig` file and
  `latest.json` when the `TAURI_SIGNING_PRIVATE_KEY` secret is set; without it the release
  goes out as before, with a warning. The app trusts the updater key with ID
  `604F8874BCA28B89`.

### Changed

- The worker strip under the conversation moved to the Pekerja tab of the right panel;
  Ctrl+T now opens that tab.

### Fixed

- The Windows setup program now always puts a **Mandor** shortcut on the desktop, next to
  the Start menu entry. Before, the desktop shortcut was only made when the box on the
  last page of the setup program stayed ticked. Installing with `/NS` still makes no
  shortcuts.

## 0.2.1 - 2026-12-23

Unduh app Windows: **`mandor-dev_0.2.1_x64-setup.exe`** (di bagian **Assets** di bawah).
File `mandor-cli-*.msi` adalah perintah `mandor` untuk terminal, bukan app-nya.

A fix for the Windows setup program. Safe writes ("Tulis aman") come in 0.3.0.

### Fixed

- The Windows setup program now always puts a **Mandor** shortcut on the desktop, next to
  the Start menu entry. Before, the desktop shortcut was only made when the box on the
  last page of the setup program stayed ticked. Installing with `/NS` still makes no
  shortcuts.
- The README says which download is the app (`mandor-dev_<version>_x64-setup.exe`) and
  which is the `mandor` command (`mandor-cli-*.msi`).

## 0.2.0 - 2026-12-23

The first release under the name Mandor Dev, and the first build of the Windows desktop
app. The setup program is `mandor-dev_0.2.0_x64-setup.exe` (per user, no admin rights,
not code-signed yet, so SmartScreen warns). The `mandor` command keeps shipping for
Windows, macOS and Linux.

### Added

- The first build of the desktop app, **Mandor** (`mandor-dev.exe`, crate `mandor-dev` in
  `app/`): a Tauri 2 window with a Svelte 5 + TypeScript interface, a sidebar and a status
  line. A tray icon opens the window, shows how many tasks run, pauses the queue and quits,
  and starting Mandor a second time shows the running window. Windows gets a per-user NSIS
  setup program (no admin rights, not code-signed yet); CI builds it on every pull request.
- First-run check in the app: worker CLIs on PATH with their versions, whether a saved CLI
  login file exists (by path only, never opened), and every login mode marked allowed or
  refused by the ToS table, explained in Indonesian.
- Tim (teams): a main agent and up to three helper agents with a CLI, login mode, model and
  role, with templates. `mandor-core::team` checks a Tim against the ToS table when it is
  put together (Claude subscription only as the main agent, one Codex subscription per Tim,
  OpenCode and omp by API key only, Antigravity by its own login only, no subscription when
  the table is old or `CI` is set). Read-only roles only (Peneliti, Reviewer) until v0.3.
- Project folders that remember their last Tim, kept with the Tim in `app.json` in the data
  folder.
- The conversation window: `@role` sends a read-only task to a helper, live folded steps,
  a worker panel, a per-agent queue, Esc to cancel, `/` commands, history per folder.
- API keys in Windows Credential Manager; an environment variable still wins.
- A release workflow for the desktop app: pushing a version tag also builds
  `mandor-dev_<version>_x64-setup.exe` (per-user NSIS, unsigned) and adds it to the GitHub
  Release.
- `Runner::execute_observed` streams each worker event to a callback, and tasks started
  from the app are recorded with origin `app` in `state.db`.

### Changed

- The project is renamed to **Mandor Dev**. The app and the command are called Mandor and
  `mandor`; the repository, packages and installers are called `mandor-dev`. Mandor
  becomes a Windows desktop app in v0.2 (see the Roadmap in the README); the command and
  the MCP server stay. Everything that said `sasori` (and before that `dalang`) now says
  `mandor`:
  - binary `sasori` -> `mandor`, crates `sasori-*` -> `mandor-*`, repository
    `kele-dev/sasori-cli` -> `kele-dev/mandor-dev`, release archives
    `sasori-cli-<target>` -> `mandor-cli-<target>`, MSI `mandor-cli`.
  - MCP server name `sasori` -> `mandor`, tools `sasori_*` -> `mandor_*`
    (`mandor_workers`, `mandor_delegate`, `mandor_result`, `mandor_cancel`).
  - environment variables `SASORI_*` -> `MANDOR_*` (`MANDOR_DATA_DIR`,
    `MANDOR_EXPERIMENTAL`, `MANDOR_DEPTH`, `MANDOR_LOG`, and the installer's
    `MANDOR_VERSION`, `MANDOR_INSTALL_DIR`, `MANDOR_NO_MODIFY_PATH`). The old names are no
    longer read.
  - schema ids `sasori.*/v0` -> `mandor.*/v0`, and the worker's closing block
    `<sasori-result>` -> `<mandor-result>`.
  - The library crates are marked `publish = false`.
- The data folder is now the `mandor` one. On the first run without `MANDOR_DATA_DIR`,
  Mandor moves the Sasori data folder, or else the Dalang one, there, so your task history
  stays. See "Moving from Dalang or Sasori" in the README.
- The installer banner is a mandor (site foreman) in a hard hat instead of a scorpion. The
  installers no longer talk about a private repository, and they say so when a release has
  no `mandor` build (as with Dalang v0.1.0).

The Windows MSI keeps the same upgrade code, so installing it removes an MSI install of
Dalang CLI or Sasori CLI and its `PATH` entry.

### Earlier in this cycle: Dalang CLI -> Sasori CLI (never released)

- The project was renamed from Dalang CLI to **Sasori CLI**. Everything that carried the old
  name now says `sasori`:
  - binary `dalang` -> `sasori`, crates `dalang-*` -> `sasori-*`, repository
    `kele-dev/dalang-cli` -> `kele-dev/sasori-cli`, release archives
    `dalang-cli-<target>` -> `sasori-cli-<target>`, MSI `sasori-cli`.
  - MCP server name `dalang` -> `sasori`, tools `dalang_*` -> `sasori_*`
    (`sasori_workers`, `sasori_delegate`, `sasori_result`, `sasori_cancel`).
  - environment variables `DALANG_*` -> `SASORI_*` (`SASORI_DATA_DIR`,
    `SASORI_EXPERIMENTAL`, `SASORI_DEPTH`, `SASORI_LOG`, and the installer's `SASORI_VERSION`,
    `SASORI_INSTALL_DIR`, `SASORI_NO_MODIFY_PATH`). The old names are no longer read.
  - data folder `dalang` -> `sasori` (see "Moving from Dalang" in the README).
  - schema ids `dalang.spec/v0`, `dalang.prompt/v0`, `dalang.result/v0`,
    `dalang.workers/v0` -> `sasori.*/v0`, and the worker's closing block
    `<dalang-result>` -> `<sasori-result>`.
- The installer banner is a scorpion (sasori) instead of a wayang gunungan.

The new Windows MSI uses the same upgrade code, so installing it removes an MSI install of
Dalang CLI and its `PATH` entry.

## 0.1.0 - 2026-12-22

First release. Prebuilt binaries for Windows (x86_64, with an MSI installer), macOS (Intel,
Apple silicon) and Linux (x86_64, arm64), and one-line installers for macOS, Linux and
Windows (`install/install.sh`, `install/install.ps1`) that check the SHA-256 and put
`dalang` on `PATH`.

### Added

- `dalang run`: runs one read-only task (`explore`, `review`, `research`) on Claude Code or
  Codex CLI, supervises the whole process tree (Windows Job Objects, Unix process groups)
  and returns a normalized `result.json` (`dalang.result/v0`) with fixed exit codes.
- `dalang mcp`: MCP server on stdio with `dalang_workers`, `dalang_delegate`,
  `dalang_result` and `dalang_cancel`, so a main CLI can hand work to another CLI.
- `dalang result`, `dalang cancel` and `dalang workers`.
- `state.db` (SQLite) records every task, its run and its token usage.
- ToS policy table compiled into the binary: Claude Code only with an API key; Codex
  subscription is opt-in, personal use, one task at a time.
- Experimental adapters for Antigravity CLI (`agy`), OpenCode and omp, off unless
  `DALANG_EXPERIMENTAL` or `--experimental` is set.
