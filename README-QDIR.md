# Arke-Q 1.0.3

An unofficial fork of [Arke](https://github.com/Koimsurai/Arke) (based on upstream
Arke v0.15.0) that adds Q-Dir-style quad layouts and layout/folder presets. This fork
lives at <https://github.com/huenlil/Arke-Q>; it is not affiliated with the upstream
project. Arke-Q is a separate app from Arke: its own name, red icon, settings/session
data and single-instance identity, so the two can be installed and run side by side
(see "Coexisting with upstream Arke" below).

Arke is Copyright (C) 2026 Koimsurai and is licensed under the GNU Affero General Public
License, version 3 only (see [LICENSE](LICENSE) and [NOTICE](NOTICE), both kept unchanged).
This fork is a modified version: the quad layouts, per-quadrant tab strips, presets support
and everything described below were added on top of upstream Arke, and the same AGPL-3.0
terms apply to the whole.

## What is added

Seven layout presets per window:

- **Classic single** — upstream Arke's single pane.
- **Classic dual** — upstream Arke's split view (two panes in one tab), including
  synchronized browsing and folder comparison.
- **Quad 2×2** — four quadrants in a grid, with draggable vertical/horizontal dividers
  (double-click a divider to reset it to 50/50; ratios are kept between 15% and 85%).
- **1+2 / 2+1** — three panes: one tall pane beside a stacked pair (draggable
  dividers, sharing the quad ratios).
- **Three columns** — three panes side by side (equal widths).
- **Quad four columns** — four quadrants side by side (equal widths for now).

In a quad layout each quadrant (Q1–Q4, reading order) has **its own tab strip, tab list and
active tab**, and browses independently: path, history, view, sorting, filtering and
selection are per tab as usual. The quadrant with the keyboard is outlined and its Q badge
is highlighted; clicking anywhere in a quadrant focuses it.

- Each quadrant's strip shows its tabs (title, pin mark, close button), highlights the
  quadrant's active tab, and has a new-tab button. Middle-click closes a tab.
- Tabs drag within their strip to reorder, or into another quadrant's strip at the
  insertion line (dropping on a quadrant body appends there); they also move from the
  tab context menu or with the keyboard (below). A quadrant is never left empty: entering quad, closing a quadrant's
  last tab, or moving its last tab away leaves a fresh Home tab behind.
- Tab commands act on the active quadrant in quad layouts: new/close/next/previous tab,
  duplicate, reopen closed tab, Ctrl+1…9, and close other/all/after/duplicate tabs.
- Pinned tabs are pinned within their quadrant (pinned first in that quadrant's strip).
  In classic layouts the upstream rule applies again: pinned tabs are the list's prefix.
- Context menus in multi-pane layouts offer target-pane submenus (**Copy to
  pane**, **Move to pane**, **Open in pane**) listing every other quadrant by
  name or folder.
- Files can be dragged between quadrants with the usual Explorer drop targets.
- The sidebar still lists every tab, grouped by quadrant with a Q1–Q4 badge in quad
  layouts, so the sidebar and the strips never disagree. The layout-cycle button sits in
  the sidebar's Tabs heading and at the end of the tab strip.
- Home renders inside its quadrant. Settings opens full-page with a close
  button in multi-pane layouts; Recycle Bin, What's New and Welcome also remain
  whole-window pages (see limitations).
- Multi-pane layouts share one full-height resizable preview pane on the right by
  default (following the active quadrant, like Q-Dir), with a toggle in
  **Settings › Browsing › Preview pane** to switch back to per-quadrant
  previews; state is saved with the session and presets.

Pane names are customizable: double-click (or right-click) a pane's Q badge to rename
it (empty brings back Q1–Q4). Names are shared by pane index across layouts, show in
the badge, the sidebar grouping and move-tab menus, and persist in sessions, presets
and `.qdr` exports (`ArkePaneNameN`). Tabs can carry a color mark (tab context menu ›
Tab color, 8 colors or none): a colored bar/dot on every tab strip and the sidebar,
saved with the tab in sessions, presets and `.qdr` (`ArkeTabColor{view}_{slot}`).

Switching layouts never loses tabs: in a three-pane layout Q4's tabs stay dormant with
their assignment (clicking one in the sidebar switches back to quad 2×2 to show it),
and returning to a four-pane layout restores them; entering quad turns a split tab's second pane into a
tab of its own in the same quadrant (a tab merged from two tabs gives the dragged tab its
id, pin and name back), fills empty quadrants with Home tabs, and leaving quad keeps every
tab and its quadrant assignment, so returning to quad restores the grouping.

## Pane colors

Right-click a pane badge (Q1–Q4 or its custom name): **Rename pane**, or **Pane
color** — 8 spectrum-balanced solid colors (Blue, Cyan, Teal, Green, Orange, Red,
Purple, Pink) and 6 harmonious diagonal gradients (Sunset, Ocean, Aurora, Flame,
Forest, Lavender), shown with live color/gradient swatches and group separators
in the submenu, **Custom hex…** (`#RRGGBB`, `#AARRGGBB`, or
`grad:#RRGGBB:#RRGGBB:right|down|diag` typed in the badge), or clear. A chosen
color or gradient washes cleanly across both the pane tab strip (richer) and the
entire pane body (file list and Home paper, softer so text stays readable in
light and dark themes), with a matching colored border (thicker on the active
pane). Colors are by pane index, shared across layouts, saved in the session and
presets, and exported/imported in `.qdr` as `ArkePaneColorN`.

## File in use: who has it open

When a delete, move or rename fails because items are in use, Arke-Q asks Windows'
Restart Manager which programs hold them (including files inside a folder) and names
them in a dialog instead of only saying "open in another program". One program:
**Switch to** it (the dialog stays open) or **Try again**. Several programs: tick the
ones to close — they are asked to close as their close button does, never terminated,
so unsaved work is asked about — then **Close ticked & retry**, **Skip held items**
(continue with the rest), **Try again**, or Cancel. If a program still holds the items
after closing, the dialog returns with whoever is left. Undo works as for any operation.

## Batch rename

Selecting several items and pressing F2 (or Rename in the context menu) opens a
batch-rename dialog instead of renaming at once: a name for all of them, find &
replace on each item's own name (clear the name field to use it), match-case, and
numbering before or after the name with its own start number, digit count
(zero-padding) and separator. The preview lists every old → new name live;
duplicates inside the batch, names already in the folder and invalid names are
flagged and block applying, so nothing is overwritten. Extensions are kept per
item. With the defaults the result is the old multi-rename outcome —
"name (1)", "name (2)", … — and the whole batch is one operation, so Ctrl+Z
undoes it at once. Single-item rename is unchanged.

## Presets

- **Layout presets** are the seven layouts above. Cycle them with `Ctrl+Alt+Q`, pick one
  from the command palette or the Tabs heading's menu, or bind keys in
  Settings › Keyboard shortcuts.
- **Folder presets** are Arke's saved Workspaces, extended: saving a workspace now also
  records the layout, each tab's quadrant, each quadrant's active tab, the active quadrant
  and the divider ratios. Opening the preset restores all of it. Save, load, update,
  rename and delete work as upstream; a preset saved in a quad (or dual) layout shows its
  layout beside its tab count in the Workspaces list.
- **Session restore** saves and restores the same fields per window, so a quad window
  comes back as it was.

Saved workspaces live in the **bottom row of the sidebar** (as introduced in Arke 0.15.0):
click an icon to switch, click **+** to save the current tabs as a workspace, click the
Workspaces/presets menu button in the sidebar footer (also shown in the collapsed rail when
no workspaces are saved yet), or click the current workspace's icon (or the **Tabs** heading
when tabs are vertical, or run "Workspaces" from the command palette) to open the workspace
popup menu. Right-click any workspace icon to rename it, change its icon/color, update it,
toggle automatic tab syncing, export it as a `.qdr` file, or delete it. The `.qdr`
import/export actions are also in the Workspaces popup menu and the command palette
("Workspaces", "Import Q-Dir preset (.qdr)", "Export Q-Dir preset (.qdr)").

## Q-Dir preset files (.qdr)

**Import** (Workspaces popup menu → "Import Q-Dir preset (.qdr)…", or the command palette): pick
a `.qdr` file; it becomes a new saved preset named after the file (a free name if taken)
and opens immediately. Both shapes Q-Dir writes are read:

- Real Q-Dir exports (UTF-16LE): `Folder1`…`Folder4` is each view's active tab and
  `FolderN_M` its other tabs at their original indices (the active index is the gap, or
  past the end); values are percent-encoded shell item id lists (PIDLs), from which the
  folder path is reconstructed — drive, then each folder's long name; This PC and
  known-folder GUIDs (Desktop, Downloads, Documents, Pictures, Music, Videos, profile)
  map to those folders. A tab whose location has no folder path here is skipped and the
  notice says how many were skipped.
- Hand-written files in SoftwareOK's FAQ shape: `Dir1`…`Dir4` and `DirN_1`…`DirN_15`
  plain paths or `shell:` names (`shell:desktop`, `shell:MyComputerFolder`,
  `shell:UsersFilesFolder`, `shell:windows`, `shell:::{CLSID}`, …), `%ENV%` expansion,
  comments and unknown keys ignored. UTF-8, UTF-16LE/BE and lossy ANSI are accepted.

`Focus` is the active view, `SP0`/`SP1`/`SP2` the splitter ratios (about /10000, clamped
to 15–85%). `ViewMode=0` is Q-Dir's four views and imports as quad 2×2; other ViewMode
values are not published, so the layout is inferred from how many views have folders
(one: classic single, two: classic dual with the first tabs paired as a split, three:
three columns, four: quad 2×2). Three-pane layouts export `ViewMode=0` (Q-Dir's
four-view mode) with `ArkeLayout=` carrying the exact layout for Arke. Q-Dir-only settings (tree, colors, preview, column layout) are not imported.

**Export** (Workspaces popup menu → "Export current as .qdr", right-click a saved
workspace icon → "Export as Q-Dir preset (.qdr)", or the command palette): writes `<preset name>.qdr` to Downloads (a free
name there; Arke has no save dialog, as with settings export) and the notice says where
it landed. The file is UTF-16LE with CRLF like Q-Dir's own, in the FAQ's `DirN` shape:
`DirN` is the view's **active** tab and `DirN_1`… the rest in tab order (at most 16 per
view), known folders written back as `shell:` names, plus `ViewMode`, `Focus`, the `SP`
ratios and an `ArkeLayout=` key Q-Dir ignores, which lets Arke re-import its own export
with the exact layout (including four columns, which Q-Dir's ViewMode cannot express
here). Compatibility level: Arke re-imports its exports exactly; Q-Dir reading them
follows SoftwareOK's documented hand-written format but has not been verified against
Q-Dir itself, and no binary `Folder` PIDLs are synthesized.

## Copy path without quotes

"Copy path" (menu, sidebar, Ctrl+Shift+C) writes the path plain, without surrounding
quotes — `C:\terry\Misc_Outside`, spaces included; several selected items are one path
per line (Arke-Q issue #2). Settings › Context menu can still switch it to quoted
(Explorer-style) or forward slashes; an existing explicit choice is kept.

## Feature requests and bugs

Colleagues: please open an issue on this fork —
<https://github.com/huenlil/Arke-Q/issues/new/choose> — feature request or bug report
(the forms ask for the situation, current/expected behavior, Arke-Q version/commit and
Windows version; bugs also reproduction steps). Issues are welcome here; pull-request
policy is unchanged from upstream (see CONTRIBUTING.md).

## Keyboard

| Key | Action |
| --- | --- |
| Ctrl+Alt+Q | Cycle layout: single, dual, 1+2, 2+1, three columns, quad 2×2, quad four columns |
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

## Coexisting with upstream Arke

Arke-Q is a separate application from upstream Arke, with a red version of the mark, so
both can be installed and run at the same time:

- **Program**: `Arke-Q.exe` (Linux: `Arke-Q`, video host `arke-q-video-host`, index
  service `arke-q-indexd` / Windows service `ArkeQIndex`, systemd unit
  `arke-q-indexd.service`). Window titles, the tray icon, About and `--version` say
  Arke-Q; the window class is `ArkeQWindow`.
- **Taskbar / desktop identity**: AppUserModelID `Huenlil.Arke-Q` (portable copies get a
  per-path suffix as upstream does); on Linux the app id is
  `io.github.huenlil.Arke-Q` (desktop entry, autostart entry, icons, polkit action,
  keyring schema). Shortcuts are `Arke-Q.lnk`.
- **Single instance**: the resident pipe is `\\.\pipe\arke-q…` (Linux: an `arke-q…`
  socket in the runtime folder), so a second Arke-Q launch hands its folder to the
  resident Arke-Q, never to Arke, and vice versa. There is no named mutex.
- **Data folders**: `%APPDATA%\Arke-Q` and `%LOCALAPPDATA%\Arke-Q` on Windows
  (`~/.config/arke-q`, `~/.local/state/arke-q`, `~/.cache/arke-q` on Linux), log
  `arke-q.log`; portable mode uses `data-arke-q` next to the exe. Saved passwords are
  `Arke-Q:…` in Credential Manager (upstream's `Arke:…` are never read or deleted).
- **Registry**: the folder-open COM class is Arke-Q's own CLSID
  `{814CD15E-092D-4CB0-AC20-FDA38C46E6BB}`. There is no installer. Linux packages are named `arke-q` and install `/usr/bin/Arke-Q`;
  `install.sh --package` is refused until Arke-Q has a package repository, because
  upstream's repository would install upstream Arke.
- **Updates** check this fork's releases (`Arke-Q-<version>…` assets), never
  upstream's, so an update cannot replace Arke-Q with Arke.

**Migration from a pre-split Arke-Q.** Earlier Arke-Q builds shared upstream Arke's data
folder, so your session and presets may live in `%APPDATA%\Arke` (portable: `data`
next to the exe). On the first start of a split build, the roaming files there —
`settings.json` (with the session), `workspaces.json` (the presets), shelf, folder
views, search history and trusted host keys — are *copied* into the Arke-Q folder:
only files Arke-Q does not already have, each written through a temporary name, and
the old folder is only read, never changed, so upstream Arke keeps its data exactly as
it was. A `.arke-q-migrated` marker in the new folder makes it happen once, so a
preset you delete in Arke-Q is not resurrected from the old folder. The folder-handler
backup is not copied (Arke-Q takes its own before writing registry values), and
local/cache files (log, index, thumbnails, downloaded updates) are rebuilt rather
than copied — copying downloaded updates could install upstream Arke over Arke-Q.
Saved passwords are not migrated either; Arke-Q asks again and stores them under its
own name. Copying was chosen over reading the old folder as a fallback: a fallback
would keep the two programs silently sharing one settings file, which is exactly the
collision this split removes.

**Still shared, by design.** A few things are singletons of the operating system, so
the two programs cannot both own them: the "Open folders in …" folder verbs and Win+E
(Windows), the default file manager registration (`org.freedesktop.FileManager1`,
`mimeapps.list` on Linux), and a global hotkey both are configured to use. Turning
one of those on in Arke-Q points it at Arke-Q (and turning it on in Arke points it
back); everything else above stays separate either way. Interface texts still say
"Arke" in many sentences — that is upstream's copy, not an identity the system keys
on — while the name the system shows (title, tray, taskbar, installer, About) is
Arke-Q.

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

- `cargo clippy -p arke-app --all-targets -- -D warnings` — passes.
- `cargo fmt --all` — applied; `cargo xtask i18n check` — passes.
- `.qdr` tests pass (5 passed, 1 ignored): the SoftwareOK FAQ example, tab collection /
  Focus / SP clamping / env expansion, UTF-16 and bad files, a synthetic binary-PIDL
  `Folder` file, and export→import round-trip. A real Q-Dir 11.73 export was also
  imported locally (30 tabs across the four views, 1 network tab skipped with a notice);
  that file is not in the repository.
- Quad tests pass (11 passed); the copy-path style test passes (plain by default).
- Release: `GITHUB_REF_NAME=v1.0.0 bash .github/release-tag.sh` passes,
  `cargo xtask release-version stable` prints `1.0.0`, `cargo test -p xtask` passes
  (55 passed), and publishing without a minisign secret skips signing instead of
  failing (see Release).
- Windows GUI behavior and Q-Dir itself reading Arke-Q's `.qdr` export have not been
  manually verified yet; the first tagged release build runs in CI.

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

## Release

Arke-Q **1.0.0** (tag `v1.0.0`) is the first release of this fork, based on upstream
Arke v0.14.2. The version lives in `Cargo.toml` (`[workspace.package] version`, taken by
`arke-app` and `arke-indexd`); `cargo xtask release-version stable` prints it, and a stable
tag must match it exactly (`.github/release-tag.sh` checks, and stable also requires no
pending changesets in `.changeset/`). Releases are published to this fork
(`huenlil/Arke-Q`, from `release.toml`), not to upstream.

### Build locally

Releases are **portable-only**: no installer is built or published. Linux jobs run only for RC tags, or stable with
`LINUX_STABLE=true`.

The red icons are binary files in the repo (`crates/app/assets/brand/arke-q.ico`,
`arke-q-32.png`, `arke-q-96.png`, `packaging/linux/icons/arke-q-*.png`), rendered from the SVGs by `cargo run -p genicon`; commit the
regenerated files after changing the SVGs.

On Windows (both architectures):

```powershell
cargo xtask build stable              # x64 + ARM64 into dist\
cargo xtask build stable --arch x64   # just one architecture
```

On Linux, `cargo xtask build stable --arch x86_64` (or `aarch64`) makes the tarball and,
with nFPM on the PATH, the .deb/.rpm/Arch packages. `build` only packages into `dist/`;
it uploads nothing.

### Publish by tag (the normal way)

Commit and push everything the release should contain, then tag that commit:

```bash
git tag v1.0.0 && git push origin v1.0.0
```

Pushing a `v*` tag runs `.github/workflows/release.yml`: tests, a Windows x64
build, then a publish job that creates the GitHub release (as a draft until every
file is up). Linux builds run for RC tags (`v1.0.0-rc.1`), and for stable only once the
repository variable `LINUX_STABLE` is `true`, so 1.0.0 ships for Windows alone unless
that variable is set first.

Release artifacts (each downloadable file also has a `.sha256`, and a `.minisig2` when
signed — see Signing below):

- `Arke-Q-1.0.0.exe` (x64 only; no ARM64 build) — portable (the only program
  download; there is no installer)
- `THIRD_PARTY_LICENSES.md`
- Release notes are on the release page itself; when signed, the updater's
  `Arke-Q-<version>-notes.md` (with its `.minisig2`) is uploaded as well. No `.pdb`
  symbols or `install.sh` are published
- Stable only, the same exe without the version (`Arke-Q.exe`) for
  `releases/latest/download/…` links
- With Linux: `Arke-Q-1.0.0-linux-<arch>.tar.gz` / `.deb` / `.rpm` / `.pkg.tar.zst`

### Verify a download (SHA-256)

Download the file and its `.sha256` into the same folder, then:

```powershell
# Windows PowerShell: compare with the hash in Arke-Q-1.0.0.exe.sha256
Get-FileHash .\Arke-Q-1.0.0.exe -Algorithm SHA256
```

```bash
sha256sum -c Arke-Q-1.0.0.exe.sha256   # Linux / Git Bash; prints OK
```

A matching hash proves the download arrived whole; on its own it does not prove who
published it (whoever can replace the file can replace the hash too) — that is what the
minisign signature is for.

### Publish by hand instead

If the workflow is unavailable, build locally (above) and upload `dist/` yourself, e.g.
with the GitHub CLI from the repository root:

```bash
gh release create v1.0.0 dist/Arke-Q-1.0.0.exe dist/Arke-Q-1.0.0.exe.sha256 # …and the rest of dist/
```

(or create the release on the GitHub web page for tag `v1.0.0` and attach the files).
The fixed-name copies (`Arke-Q.exe` etc.) are made by `cargo xtask publish`, not by
`build`, so a hand upload that wants them must copy the files under those names (with
their own `.sha256`) first. `GITHUB_TOKEN=<token> cargo xtask publish stable` does the
whole thing locally — build, checksums, signing if a key is set, upload — against the
repo in `release.toml`.

### Signing (Minisign 2, post-quantum SLH-DSA)

The whole flow — tag, workflow, signing, and how the app updates itself — is
written up in [docs/release-flow.md](docs/release-flow.md) for reference.

Releases are signed with Minisign 2 SLH-DSA-SHA2-128s keys (`.minisig2` files);
the public key is built into the app (`KEYS` in `crates/app/src/update_sig.rs`).
That must not block a release, though: **without
the `MINISIGN_SECRET_KEY` repository secret, publishing skips signing** — no `.minisig2`
files are uploaded, the workflow log warns, and the release notes state the release is
unsigned. The `.sha256` files are still published. Consequences: downloads should be
verified by SHA-256 as above, and the in-app updater, which only installs signed
updates, will not install an unsigned release — users update by downloading the new
version themselves. (Minisign is also not Windows Authenticode signing; the exe is not
Authenticode-signed either way.)

To set up (or rotate) the signing key, do this **before** tagging:

1. Generate an unencrypted key pair with Minisign 2 (do **not** add `-E`: that
   makes a classic Ed25519 key, which the app no longer accepts; the public key
   starts with `U0`). CI cannot type a password; keep the secret key file
   somewhere safe and backed up, and never commit it:

   ```bash
   minisign -G -W -s arke-q-minisign.key -p arke-q-minisign.pub
   ```

2. Put the public key (the `U0…` line of `arke-q-minisign.pub`) into `KEYS` in
   `crates/app/src/update_sig.rs` and commit that. This is
   required: publishing checks that the secret matches a public key built into the app
   and stops if it does not, so a release signed by a key no shipped copy knows would
   be uninstallable by the updater. Note the transition: copies already installed
   without your public key cannot verify your signed releases, so the first release
   containing the new public key still has to be installed by hand.
3. In the GitHub repository, go to Settings → Secrets and variables → Actions →
   New repository secret, name it `MINISIGN_SECRET_KEY`, and paste the contents of
   `arke-q-minisign.key` (the whole file, or just its key line).
4. Check it before tagging (with the same value in your environment):

   ```bash
   MINISIGN_SECRET_KEY="$(cat arke-q-minisign.key)" cargo xtask sign-check
   ```

   It prints whether the key matches the one built into the app; with no key set it
   reports that releases will be unsigned. Once the secret is set, tagged releases are
   signed automatically (each download gets a `.minisig2`, and the signed
   `Arke-Q-<version>-notes.md` the updater shows is uploaded too) and the
   unsigned notice disappears. Verify a download by hand with
   `minisign -Vm Arke-Q-<version>.exe -P <the U0… public key>`.
