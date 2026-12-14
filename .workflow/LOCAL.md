# Local settings for this repo

<!-- kit-map (read by install.py; one "key: path" per line, paths from the repo root)
agent-file: AGENT.md
status: .workflow/STATUS.md
parking: .workflow/PARKING_LOT.md
moves: .workflow/MOVES.md
ledger: .workflow/LEDGER.md
-->

## Where things live

- Status: `.workflow/STATUS.md` (your own notes; `docs/STATUS.md` stays the wave gate record kept by the loop)
- Parking lot: `.workflow/PARKING_LOT.md`
- Moves log: `.workflow/MOVES.md`
- Ledger: `.workflow/LEDGER.md`

## Local exceptions

- The loop-build workflow and its subagents run unattended: they skip the load check and never
  write to `.workflow/STATUS.md`. Never edit `.claude/` from a task still holds.
- Human-only steps stay in `docs/HUMAN-*.md`.
