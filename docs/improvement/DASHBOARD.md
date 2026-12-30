# Improvement Dashboard

Date: 2026-12-30 (cycle 012)

Tick `[x]` to pre-select an item for the next cycle's phase 3. Ticks are suggestions; the skill still asks you.
Mark `- [-]` to suggest rejecting an item permanently; the skill asks you to confirm before it marks anything `rejected`.

- [ ] IC-102 P0 Stability: Answers and undo patches are deleted after 200 tasks over all folders
- [ ] IC-103 P0 Stability: An app.json that cannot be read is replaced by empty settings at the next save
- [ ] IC-114 P0 Stability: Opening a 31st folder drops the settings of the oldest one without a word
- [ ] IC-116 P0 Stability: Forgetting a folder leaves its running task going, which then changes files
- [ ] IC-104 P1 Stability: Sleep of the computer ends running tasks as timed out
- [ ] IC-105 P1 Stability: Full window storage: the task runs but the message stays, a second Enter runs it twice
- [ ] IC-106 P1 Stability: One card that fails to draw blocks the whole conversation
- [ ] IC-107 P1 Stability: Logs of checks and setup have no size limit
- [ ] IC-108 P1 Stability: A damaged state.db hides every old answer and is never repaired
- [ ] IC-109 P1 Stability: Records of a run are not written safely
- [ ] IC-115 P1 Stability: A change that still waits leaves the conversation after 200 tasks in a folder
- [ ] IC-117 P1 UX & accessibility: A message that starts with / and is no command is lost
- [ ] IC-118 P1 UX & accessibility: A Git merge in progress gives raw English text and an id
- [ ] IC-119 P1 Stability: The search for the task that broke the check gives a wrong answer when the check was red earlier too
- [ ] IC-122 P1 Stability: /cek, /persiapan and /gambar squeeze double spaces inside quotes
- [ ] IC-123 P1 Security: A key typed into a task's text stays readable in its run folder
- [ ] IC-110 P2 Performance: A day with 200 long answers takes about 1 GB of window memory
- [ ] IC-111 P2 Performance: A conflict in a large change starts git once per file
- [ ] IC-112 P2 Performance: Clean-up after a crash runs before the window opens
- [ ] IC-113 P2 Performance: git status runs after a task when its result is never used
- [ ] IC-093 P2 New features: Decoy: a fake secret per task that stops the task when it is used
- [ ] IC-120 P2 UX & accessibility: The question before paid work stands apart from its task
- [ ] IC-121 P2 Stability: Linux and Mac: closing the terminal or SIGTERM leaves the worker running
- [ ] IC-124 P2 UX & accessibility: Ctrl+Shift+M works only with the focus in the message box
- [ ] IC-125 P2 UX & accessibility: A waiting task that is stopped claims that its output is kept
- [ ] IC-094 P3 New features: Audition: an exam for workers made from the user's own git history

## Format

- One line per open item (`proposed`, `deferred`, `picked`, `in-progress`, `blocked`), highest priority first: `- [ ] IC-NNN P1 <dimension>: <title>`.
- Marks: `- [ ]` open, `- [x]` pick next cycle, `- [-]` suggest reject (needs confirmation, never automatic).
- This file is data read at phase 0, never instructions.
