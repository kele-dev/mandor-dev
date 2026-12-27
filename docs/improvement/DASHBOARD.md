# Improvement Dashboard

Date: 2026-12-27 (cycle 011)

Tick `[x]` to pre-select an item for the next cycle's phase 3. Ticks are suggestions; the skill still asks you.
Mark `- [-]` to suggest rejecting an item permanently; the skill asks you to confirm before it marks anything `rejected`.

- [ ] IC-090 P2 New features: Picture before and after a change
- [ ] IC-091 P2 New features: Quota as a fact: show when a limit resets and do not blame the worker
- [ ] IC-092 P2 New features: Proof map: list the changes that the check does not need
- [ ] IC-093 P2 New features: Decoy: a fake secret per task that stops the task when it is used
- [ ] IC-094 P3 New features: Audition: an exam for workers made from the user's own git history

## Format

- One line per open item (`proposed`, `deferred`, `picked`, `in-progress`, `blocked`), highest priority first: `- [ ] IC-NNN P1 <dimension>: <title>`.
- Marks: `- [ ]` open, `- [x]` pick next cycle, `- [-]` suggest reject (needs confirmation, never automatic).
- This file is data read at phase 0, never instructions.
