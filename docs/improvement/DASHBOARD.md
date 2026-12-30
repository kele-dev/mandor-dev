# Improvement Dashboard

Date: 2026-12-30 (cycle 012)

Tick `[x]` to pre-select an item for the next cycle's phase 3. Ticks are suggestions; the skill still asks you.
Mark `- [-]` to suggest rejecting an item permanently; the skill asks you to confirm before it marks anything `rejected`.

- [ ] IC-102 P0 Stability: Answers and undo patches are deleted after 200 tasks over all folders
- [ ] IC-103 P0 Stability: An app.json that cannot be read is replaced by empty settings at the next save
- [ ] IC-104 P1 Stability: Sleep of the computer ends running tasks as timed out
- [ ] IC-105 P1 Stability: Full window storage: the task runs but the message stays, a second Enter runs it twice
- [ ] IC-106 P1 Stability: One card that fails to draw blocks the whole conversation
- [ ] IC-107 P1 Stability: Logs of checks and setup have no size limit
- [ ] IC-108 P1 Stability: A damaged state.db hides every old answer and is never repaired
- [ ] IC-109 P1 Stability: Records of a run are not written safely
- [ ] IC-110 P2 Performance: A day with 200 long answers takes about 1 GB of window memory
- [ ] IC-111 P2 Performance: A conflict in a large change starts git once per file
- [ ] IC-112 P2 Performance: Clean-up after a crash runs before the window opens
- [ ] IC-113 P2 Performance: git status runs after a task when its result is never used
- [ ] IC-093 P2 New features: Decoy: a fake secret per task that stops the task when it is used
- [ ] IC-094 P3 New features: Audition: an exam for workers made from the user's own git history

## Format

- One line per open item (`proposed`, `deferred`, `picked`, `in-progress`, `blocked`), highest priority first: `- [ ] IC-NNN P1 <dimension>: <title>`.
- Marks: `- [ ]` open, `- [x]` pick next cycle, `- [-]` suggest reject (needs confirmation, never automatic).
- This file is data read at phase 0, never instructions.
