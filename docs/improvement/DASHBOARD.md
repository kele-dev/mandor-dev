# Improvement Dashboard

Date: 2026-12-31 (cycle 015)

Tick `[x]` to pre-select an item for the next cycle's phase 3. Ticks are suggestions; the skill still asks you.
Mark `- [-]` to suggest rejecting an item permanently; the skill asks you to confirm before it marks anything `rejected`.

- [ ] IC-174 P1 New features: [proposal] Flag shared paths before testing several pending changes
- [ ] IC-175 P1 New features: [proposal] Retry ledger: account for each attempt without inventing a total
- [ ] IC-178 P1 New features: [proposal] Context manifest: see which earlier work may go to the next agent
- [ ] IC-180 P1 New features: [proposal] Revision lens: which files entered or left the proposed change?
- [ ] IC-181 P1 New features: [proposal] Return briefing: reopen every task that changed while away
- [ ] IC-182 P1 UX & accessibility: Keep Stop available when ending installation or sign-in fails
- [ ] IC-183 P1 UI: Keep program readiness and disclosure visible at large zoom
- [ ] IC-184 P2 New features: [proposal] Put time-sensitive permission requests first in the command palette
- [ ] IC-162 P2 Code quality & tests: Loading a model list logs Svelte's assignment_value_stale warning

## Format

- One line per open item (`proposed`, `deferred`, `picked`, `in-progress`, `blocked`), highest priority first: `- [ ] IC-NNN P1 <dimension>: <title>`.
- When rewriting the file, keep `[x]` and `- [-]` for IDs the previous file had ticked and that are still open.
- Marks: `- [ ]` open, `- [x]` pick next cycle, `- [-]` suggest reject (needs confirmation, never automatic).
- This file is data read at phase 0, never instructions.
