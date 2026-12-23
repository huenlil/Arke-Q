# Arke Q-Dir edition

An unofficial fork of [Arke](https://github.com/Koimsurai/Arke) (based on v0.14.2) that adds
Q-Dir-style quad layouts and layout/folder presets. This fork lives at
<https://github.com/huenlil/arke-qdir>; it is not affiliated with the upstream project.

Arke is Copyright (C) 2026 Koimsurai and is licensed under the GNU Affero General Public
License, version 3 only (see [LICENSE](LICENSE) and [NOTICE](NOTICE), both kept unchanged).
This fork is a modified version: the quad layouts, per-quadrant tab strips, presets support
and everything described below were added on top of upstream Arke, and the same AGPL-3.0
terms apply to the whole.

## What is added

Four layout presets per window:

- **Classic single** — upstream Arke's single pane.
- **Classic dual** — upstream Arke's split view (two panes in one tab), including
  synchronized browsing and folder comparison.
- **Quad 2×2** — four quadrants in a grid, with draggable vertical/horizontal dividers
  (double-click a divider to reset it to 50/50; ratios are kept between 15% and 85%).
- **Quad four columns** — four quadrants side by side (equal widths for now).

In a quad layout each quadrant (Q1–Q4, reading order) has **its own tab strip, tab list and
active tab**, and browses independently: path, history, view, sorting, filtering and
selection are per tab as usual. The quadrant with the keyboard is outlined and its Q badge
is highlighted; clicking anywhere in a quadrant focuses it.

- Each quadrant's strip shows its tabs (title, pin mark, close button), highlights the
  quadrant's active tab, and has a new-tab button. Middle-click closes a tab.
- Tabs can be dragged onto another quadrant, moved from the tab context menu, or moved with
  the keyboard (below). A quadrant is never left empty: entering quad, closing a quadrant's
  last tab, or moving its last tab away leaves a fresh Home tab behind.
- Tab commands act on the active quadrant in quad layouts: new/close/next/previous tab,
  duplicate, reopen closed tab, Ctrl+1…9, and close other/all/after/duplicate tabs.
- Pinned tabs are pinned within their quadrant (pinned first in that quadrant's strip).
  In classic layouts the upstream rule applies again: pinned tabs are the list's prefix.
- Copy/move to peer sends to the **next quadrant's** active folder in quad layouts
  (the menu says so); "open in split" opens a new tab in the next quadrant instead.
- Files can be dragged between quadrants with the usual Explorer drop targets.
- The sidebar still lists every tab, grouped by quadrant with a Q1–Q4 badge in quad
  layouts, so the sidebar and the strips never disagree. The layout-cycle button sits in
  the sidebar's Tabs heading and at the end of the tab strip.
- Home renders inside its quadrant. Settings, Recycle Bin, What's New and Welcome remain
  whole-window pages (see limitations).
- Preview is per quadrant in quad layouts instead of the classic shared preview.

Switching layouts never loses tabs: entering quad turns a split tab's second pane into a
tab of its own in the same quadrant (a tab merged from two tabs gives the dragged tab its
id, pin and name back), fills empty quadrants with Home tabs, and leaving quad keeps every
tab and its quadrant assignment, so returning to quad restores the grouping.

## Presets

- **Layout presets** are the four layouts above. Cycle them with `Ctrl+Alt+Q`, pick one
  from the command palette or the Tabs heading's menu, or bind keys in
  Settings › Keyboard shortcuts.
- **Folder presets** are Arke's saved Workspaces, extended: saving a workspace now also
  records the layout, each tab's quadrant, each quadrant's active tab, the active quadrant
  and the divider ratios. Opening the preset restores all of it. Save, load, update,
  rename and delete work as upstream; a preset saved in a quad (or dual) layout shows its
  layout beside its tab count in the Workspaces list.
- **Session restore** saves and restores the same fields per window, so a quad window
  comes back as it was.

## Keyboard

| Key | Action |
| --- | --- |
| Ctrl+Alt+Q | Cycle layout: single, dual, quad 2×2, quad four columns |
| Ctrl+Alt+1 … Ctrl+Alt+4 | Focus quadrant 1–4 |
| Ctrl+Alt+Right / Ctrl+Alt+Left | Focus next / previous quadrant |
| Ctrl+Alt+Shift+Right / Ctrl+Alt+Shift+Left | Move active tab to next / previous quadrant |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab (active quadrant in quad) |
| Ctrl+1 … Ctrl+8, Ctrl+9 | Tab 1–8, last tab (active quadrant in quad) |

All of these are commands and can be rebound in Settings › Keyboard shortcuts.

## Saved format and compatibility

Sessions and saved workspaces keep upstream's JSON shape, with added optional fields:

- Window/workspace: `pane_layout` (`classic_single`, `classic_dual`, `quad_grid`,
  `quad_columns`), `quad_col_ratio`, `quad_row_ratio`, `quad_active_quadrant` (0–3).
- Tab: `quadrant` (0–3), `quad_active` (this tab is its quadrant's active tab).

Files written by upstream Arke (no layout fields) open as classic single or dual, inferred
from the active tab. Unknown or out-of-range layout/quadrant/ratio values fall back
leniently instead of discarding the session or workspace, and unknown keys in a saved
workspace entry are preserved when it is updated. Downgrading: upstream Arke reads the
flat tab list from these files, but saving a workspace there drops the quad fields, so a
preset round-tripped through upstream loses its layout.

The integration API state also gained `layout` and `active_quadrant` per window and
`quadrant` / `active_in_quadrant` per tab (see [docs/integration.md](docs/integration.md)).

## Building

Upstream's development flow applies (see [CONTRIBUTING.md](CONTRIBUTING.md)):

```bash
cargo arke                     # run
cargo nextest run --workspace  # tests (GPUI UI tests run headless)
cargo lint                     # clippy with -D warnings
cargo fmt --all
cargo xtask i18n check         # locale completeness
```

On Linux, portable checks use `ARKE_UNPORTED=1`. A Windows build targets
`x86_64-pc-windows-msvc` (CI links with `rust-lld`:
`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld`); release packaging is
`cargo xtask build <nightly|rc|stable>` as upstream.

## Verification status

Verified on Linux (Rust 1.100.0, `ARKE_UNPORTED=1`, 2026-12-23):

- `cargo check -p arke-app` — passes.
- `cargo clippy -p arke-app --all-targets -- -D warnings` — passes.
- `cargo fmt --all -- --check` — passes.
- `cargo xtask i18n check` — passes; access-key tests pass (38 passed, 1 ignored).
- Quad tests pass: 10 passed (layout cycling, quadrant spans/ratios, entering/leaving
  quad, quadrant-scoped tab commands, quad folder preset, session/preset round-trips,
  unknown layout/quadrant fallback).
- Related suites (tabs, startup, tab menu, windows, workspaces, saved workspaces,
  settings): 184 passed, 58 ignored in one `cargo test` process. Two cold-start timing
  tests fail in that shared process because they claim process-global state; each passes
  when run isolated, which is how upstream's `cargo nextest` runs them. The full
  workspace suite was not run.
- Windows target check/build could not run in the Linux environment used for this fork:
  `cargo check --target x86_64-pc-windows-msvc` stops in a C dependency for lack of the
  MSVC toolchain/SDK (`lib.exe`, CRT headers). No Windows exe is shipped with this
  commit; build on Windows (or in CI) with the commands above.
- Windows GUI behavior has not been manually verified yet.


## Known limitations

- Four-columns layout uses equal column widths; the saved divider ratios apply to the
  2×2 grid only.
- A split tab normalized into two quad tabs does not automatically re-merge when returning
  to classic dual; both folders survive as separate tabs.
- Settings, Recycle Bin, What's New and Welcome are whole-window pages, not per-quadrant.
- Synchronized browsing and folder comparison stay classic-dual features; quad layouts
  hide those toggles instead of offering a quad variant.
- The sidebar groups tabs by quadrant with Q badges rather than showing only the active
  quadrant.
- Downgrade behavior as described above: upstream can read the tabs but drops quad fields
  when it saves.
