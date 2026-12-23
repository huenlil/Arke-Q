<p align="center"><img src="crates/app/assets/brand/arke-q.svg" width="96" alt="Arke-Q logo"></p>

<h1 align="center">Arke-Q</h1>

<p align="center"><b>A Q-Dir-style file explorer for Windows that never freezes.</b><br>
GPU-rendered, written in Rust, one small portable exe — with quad panes, a tab strip
per quadrant, and presets.</p>

<p align="center">
  <a href="https://github.com/huenlil/Arke-Q/releases"><img src="https://img.shields.io/github/v/release/huenlil/Arke-Q?label=version&color=e03131" alt="Latest release"></a>
  <a href="https://github.com/huenlil/Arke-Q/stargazers"><img src="https://img.shields.io/github/stars/huenlil/Arke-Q?style=flat&label=stars&color=e03131" alt="GitHub stars"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-e03131" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-e03131" alt="AGPL-3.0"></a>
</p>

> [!NOTE]
> Arke-Q is an **unofficial fork of [Arke](https://github.com/Koimsurai/Arke)** by
> Koimsurai, based on upstream Arke v0.14.2. It is not affiliated with the upstream
> project. Arke-Q is a separate app — its own name, red icon, settings/session data
> and single-instance identity — so the two can be installed and run side by side.
> The Q-Dir additions are documented in [README-QDIR.md](README-QDIR.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/hero-dark.webp">
  <img src=".github/assets/hero.webp" alt="Arke-Q showing a folder with the preview pane and its context menu">
</picture>

<div align="center">

### Download

Arke-Q is **portable only** — there is no installer. Download the exe for your PC
from the [latest release](https://github.com/huenlil/Arke-Q/releases/latest):

| | x64 | ARM64 |
| --- | --- | --- |
| **Portable** | [Arke-Q.exe](https://github.com/huenlil/Arke-Q/releases/latest/download/Arke-Q.exe) | [Arke-Q-arm64.exe](https://github.com/huenlil/Arke-Q/releases/latest/download/Arke-Q-arm64.exe) |

Not sure which one? Most PCs are x64. Needs Windows 10 version 1809, Windows Server 2019 or later.

[All releases](https://github.com/huenlil/Arke-Q/releases)

</div>

> [!IMPORTANT]
> Arke-Q is published only here, on
> [huenlil/Arke-Q GitHub Releases](https://github.com/huenlil/Arke-Q/releases).
> Downloads from anywhere else are not Arke-Q. Each release lists SHA-256 checksums
> to check against. Releases are currently unsigned (no minisign signature), so
> update by downloading the new portable exe manually; the exes also aren't
> code-signed for Windows, so SmartScreen may ask for confirmation the first time.

## What's different from Arke

- **Quad layouts**: 2×2 grid with draggable dividers, or four columns — plus the
  classic single-pane and dual-pane layouts.
- **A tab strip per quadrant**: each quadrant has its own tabs and active tab and
  browses independently (path, history, view, sorting, filtering, selection).
- **Presets**: named layout + folder combinations, saved and restored like upstream
  workspaces, including each tab's quadrant and the divider ratios. Session restore
  keeps the quad state too.
- **Q-Dir `.qdr` import/export**: import Q-Dir preset files (both the real
  `FolderN` PIDL format and the hand-written `DirN` format) and export presets back
  to `.qdr`.
- **Separate identity**: `Arke-Q.exe`, red icon, `%APPDATA%\Arke-Q` settings, its own
  AppUserModelID and single-instance pipe, so it coexists with upstream Arke.
- **Copy path without quotes** by default.

Details, shortcuts and limitations: [README-QDIR.md](README-QDIR.md).

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>22 s</h3>to copy 20,000 small files<br><sub>File Explorer: 3½ min</sub></td>
    <td align="center" width="25%"><h3>0.2 s</h3>a folder of 20,000 files to the Recycle Bin<br><sub>File Explorer: 22 s</sub></td>
    <td align="center" width="25%"><h3>3 s</h3>to find a file anywhere on C:<br><sub>File Explorer: nothing after 90 s</sub></td>
    <td align="center" width="25%"><h3>0</h3>telemetry, accounts<br>or ads<br><sub>free and open source</sub></td>
  </tr>
</table>

## Why Arke-Q

- **It stays responsive.** Listing, sorting, thumbnails, search and file operations all run off the UI
  thread. An offline network share or a folder with 100,000 files doesn't stop you from scrolling,
  typing or switching tabs.
- **It's quick with files too.** Copies run several files at once, and a whole folder goes to the
  Recycle Bin in one step, however many files it holds.
- **It finds anything, instantly.** Arke-Q keeps a file name index of your local drives, current the
  moment you open it.
- **It's built for many folders at once.** Four quadrants with their own tab strips, presets,
  workspaces, and a classic dual-pane mode that browses in sync or compares contents.
- **It's safe with your system.** Nothing in Windows changes unless you ask for it ([what can change,
  and how it is undone](docs/system-changes.md)). Shell extensions from other programs run in a
  separate process, so a buggy one can't take Arke-Q down.

## Features

<table>
  <tr>
    <td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/layout-editor-dark.webp"><img src=".github/assets/layout-editor.webp" alt="Dragging the Delete button from the toolbar into the layout editor's bin"></picture><br><b>Layout editor</b><br>Drag the toolbar's buttons and the sidebar's sections right on the window, and hide what you don't use.</td>
    <td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/photos-dark.webp"><img src=".github/assets/photos.webp" alt="Scrolling through the Photos view, the months and years beside it"></picture><br><b>Photos view</b><br>Pictures at their own shapes, none cropped, with the months and years beside them.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/split-view-dark.webp"><img src=".github/assets/split-view.webp" alt="A tab split into two panes, details on the left and icons on the right"></picture><br><b>Split view</b><br>Two panes in a tab that browse in sync or compare their contents.</td>
    <td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/quick-look-dark.webp"><img src=".github/assets/quick-look.webp" alt="Quick Look showing a Markdown file"></picture><br><b>Quick Look</b><br>Space previews images, camera raw files, PDF, Office, Markdown, code, archives, videos and audio.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/context-menu-dark.webp"><img src=".github/assets/context-menu.webp" alt="Arke-Q's context menu"></picture><br><b>A fast context menu</b><br>Arke-Q's own, with the full Windows menu one click away.</td>
    <td width="50%" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/assets/themes-dark.webp"><img src=".github/assets/themes.webp" alt="Theme and accent color settings, light and dark"></picture><br><b>Your colors</b><br>Light, dark and dark gray themes, accent colors, and a background tint or image.</td>
  </tr>
</table>

- **Search**: as you type, in a folder or the whole computer, with filters for type, size and date, and
  inside files ([search syntax](docs/search.md)).
- **Views**: Details, List, icons, columns and Photos. Each folder remembers its view, sorting, grouping
  and columns.
- **Files**: jobs you can pause one by one, undo and redo, batch rename, and a shelf for collecting
  files.
- **Places**: network shares that fail fast when offline and take many small files at once, OneDrive
  status, phones, SFTP, WebDAV and FTP (experimental), and zip, 7z, tar and RAR archives.
- **Windows**: optionally opens folders instead of File Explorer, and scripts and launchers can talk to
  it ([integration](docs/integration.md)).
- **Keyboard and screen readers**: everything can be reached from the keyboard, every shortcut can be
  changed ([keyboard guide](docs/keyboard.md)), and it works with screen readers (checked with NVDA).

[All features](docs/features.md) · [Questions and known limitations](docs/faq.md) · [All documentation](docs/README.md) · [Changelog](CHANGELOG.md)

## Performance

<p align="center"><img src=".github/assets/responsive.gif" alt="Arke-Q on a folder of 100,000 files: scrolling, reversing the sort and opening search while it lists them, then reporting an offline server while browsing goes on (real time)"></p>

Side by side on the same PC and the same files, each timed from the key press (the timers show real
seconds). These numbers were measured on upstream Arke, which Arke-Q is built on:

| | Arke 0.14 | For comparison |
| --- | --- | --- |
| Copy 20,011 files (154 MB) into another folder | 22.2 s | File Explorer: 208.1 s |
| Send a folder of 20,011 files to the Recycle Bin | 0.2 s | File Explorer: 22.0 s |
| Delete a folder of 20,011 files permanently (Shift+Delete) | 9.1 s | File Explorer: 35.3 s |
| Move 20,000 files into another folder on the same drive | 33.6 s | File Explorer: 82.1 s |
| Extract 10,019 files from a ZIP | 7.7 s | File Explorer: 120.2 s |
| Copy 2,050 small files to a network share‡ | 21.8 s | File Explorer: 85.5 s |
| Copy a 1 GB text log to a network share‡ | 15.8 s | File Explorer: 46.0 s |
| Find one file anywhere on C:\* | 3.4 s | File Explorer: no result after 90 s |
| Open a folder with 1,000,000 files† | 2.5 s, 319 MB | File Pilot 0.8.5: 3.1 s, 667 MB · File Explorer: 5.7 s |
| Index a ReFS drive (1.3 million items) from scratch | 10.2 s | Everything 1.4.1: 118 s |

All on one PC with company-managed antivirus, which slows every program down. With Microsoft Defender
alone the gaps are smaller: [numbers from another PC](docs/benchmarks.md#with-microsoft-defender-alone).<br>
\* Outside the folders Windows Search indexes; inside them, File Explorer is much faster.<br>
† The window took 2 to 4 s to appear at each start while the antivirus checked it. From the
window appearing to the full list: Arke 0.3 s, File Pilot 2.7 s, File Explorer 5.3 s.<br>
‡ A Windows share on a laptop over Wi-Fi (about 20 MB/s). Copies run several files at once and ask
for SMB compression, which helps text most; already compressed files gain less.<br>
[How this was measured](docs/benchmarks.md)

## FAQ

<details>
<summary><b>Does AGPL affect me if I just use it, at home or at work?</b></summary>

No. The license only adds obligations when you distribute a modified Arke-Q (or offer it over a
network); using it, including inside a company, carries none.

</details>

<details>
<summary><b>What does it change on my system, and how do I remove it?</b></summary>

Nothing unless you ask. The optional search service and the optional "Open folders in
Arke-Q" setting write to the registry, and each is undone when you remove it or turn it off.
[What Arke-Q changes on your system](docs/system-changes.md) lists every key and file. Settings › About
and updates › **Remove Arke-Q from this PC** removes it all. The portable exe itself runs from
any folder and can simply be deleted.

</details>

<details>
<summary><b>Why does SmartScreen or my antivirus warn about it?</b></summary>

The exes aren't code-signed, and a new unsigned exe has no reputation with SmartScreen. Each release
comes with SHA-256 checksums to verify the download, and you can build it from source yourself.

Some antivirus software blocks each new version until you allow it. If it stops the new version after
an update, allow `Arke-Q.exe` and download again.

</details>

<details>
<summary><b>Can Arke-Q and upstream Arke run at the same time?</b></summary>

Yes. Arke-Q has its own name, red icon, settings directory (`%APPDATA%\Arke-Q`),
AppUserModelID and single-instance identity. On first launch it copies your existing
Arke settings/session/presets into its own directory once; upstream Arke's data is
left untouched. See "Coexisting with upstream Arke" in [README-QDIR.md](README-QDIR.md).

</details>

## Feedback

Bug reports and feature requests for Arke-Q go to
[huenlil/Arke-Q issues](https://github.com/huenlil/Arke-Q/issues/new/choose) — please
don't file Arke-Q issues on the upstream Arke repository. Include the Arke-Q version
or commit and your Windows version. If Arke-Q won't start, the log is
`%LOCALAPPDATA%\Arke-Q\arke-q.log`.

## Building from source

You need Windows 10 or 11, the MSVC build tools and rustup.

```bash
cargo arke                     # run
cargo nextest run --workspace  # tests
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the conventions and the release process,
[docs/architecture.md](docs/architecture.md) how the code is laid out.

## Privacy

Arke-Q doesn't collect or send any data about you or your files. It goes online only to check GitHub for
a new version (can be turned off), to download one, and to reach the network locations you open
yourself ([details](docs/system-changes.md#network-access)).

## Acknowledgements

Arke-Q exists because of [Arke](https://github.com/Koimsurai/Arke) by Koimsurai — all
of the core file-explorer work is upstream's; this fork adds the Q-Dir-style quad
layouts, per-quadrant tabs, presets and `.qdr` import/export on top.

Arke is built on [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), the UI framework
of the Zed editor. The search syntax follows [Everything](https://www.voidtools.com/), the look owes a
lot to the [Files](https://files.community/) app, and the tab sidebar is a nod to the Arc browser.
Thanks to the [LINUX DO](https://linux.do) community.

## License

[AGPL-3.0](LICENSE). Third-party notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), the
dependencies' license texts in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

Copyright © 2026 Koimsurai ([NOTICE](NOTICE))
