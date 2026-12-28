// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Q-Dir preset files (`.qdr`): import a Q-Dir Favorite as a saved workspace, and export a
//! workspace (or the open tabs) back to `.qdr` for Q-Dir.
//!
//! The format is the `key=value` text Q-Dir writes (SoftwareOK's FAQ example):
//! `Dir1`..`Dir4` are the first tab of each view, `DirN_1`..`DirN_15` its further tabs (at most
//! 16 per view), `Focus` the active view (0-based) and `SP0`/`SP1`/`SP2` the splitter positions
//! (about ten-thousandths). `ViewMode`'s exact enum is not published, so it is mapped
//! best-effort; Arke's own exports add `ArkeLayout=` (ignored by Q-Dir) so a round trip through
//! Arke keeps the exact layout. Q-Dir-only settings (tree, colors, preview) are not imported.
//!
//! Active-tab convention: `DirN` is the view's active tab, the rest follow in tab order. Arke
//! exports that way and imports `DirN` as the active tab.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::settings::{LayoutPreset, SessionTab, TabColor};

/// Tabs Q-Dir keeps per view.
const MAX_TABS_PER_VIEW: usize = 16;

/// The well-known folders a `shell:` path can mean on this computer. `None` when unknown;
/// import then keeps a readable fallback path instead of dropping the tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShellFolders {
    pub(crate) profile: Option<PathBuf>,
    pub(crate) desktop: Option<PathBuf>,
    pub(crate) downloads: Option<PathBuf>,
    pub(crate) documents: Option<PathBuf>,
    pub(crate) pictures: Option<PathBuf>,
    pub(crate) music: Option<PathBuf>,
    pub(crate) videos: Option<PathBuf>,
    pub(crate) windows: Option<PathBuf>,
}

impl ShellFolders {
    /// From the environment: the profile and its usual subfolders, and `%WINDIR%`. The UI
    /// overlays the sidebar places' real paths (redirected known folders) on top of this.
    pub(crate) fn from_env() -> Self {
        let profile = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from);
        let sub = |name: &str| profile.as_ref().map(|p| p.join(name));
        Self {
            desktop: sub("Desktop"),
            downloads: sub("Downloads"),
            documents: sub("Documents"),
            pictures: sub("Pictures"),
            music: sub("Music"),
            videos: sub("Videos"),
            windows: std::env::var_os("WINDIR")
                .or_else(|| std::env::var_os("SystemRoot"))
                .map(PathBuf::from),
            profile,
        }
    }

    fn known(&self, name: &str) -> Option<&PathBuf> {
        match name {
            "desktop" => self.desktop.as_ref(),
            "downloads" | "download" => self.downloads.as_ref(),
            "documents" | "mydocuments" | "personal" => self.documents.as_ref(),
            "pictures" | "mypictures" => self.pictures.as_ref(),
            "music" | "mymusic" => self.music.as_ref(),
            "videos" | "myvideos" => self.videos.as_ref(),
            "windows" | "windir" | "systemroot" => self.windows.as_ref(),
            // This PC has no folder path of its own in Arke; the profile is the closest
            // landing place (documented in README-QDIR.md).
            "usersfilesfolder" | "profile" | "userprofile" | "home" | "mycomputerfolder"
            | "thispc" | "computer" => self.profile.as_ref(),
            _ => None,
        }
    }

    /// The `shell:` name a path is written back as, when it is exactly a known folder.
    fn shell_name(&self, path: &Path) -> Option<&'static str> {
        let same = |known: &Option<PathBuf>| {
            known.as_ref().is_some_and(|k| {
                k.to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            })
        };
        if same(&self.desktop) {
            Some("shell:Desktop")
        } else if same(&self.downloads) {
            Some("shell:Downloads")
        } else if same(&self.documents) {
            Some("shell:Documents")
        } else if same(&self.pictures) {
            Some("shell:Pictures")
        } else if same(&self.music) {
            Some("shell:Music")
        } else if same(&self.videos) {
            Some("shell:Videos")
        } else if same(&self.windows) {
            Some("shell:windows")
        } else if same(&self.profile) {
            Some("shell:UsersFilesFolder")
        } else {
            None
        }
    }
}

/// A preset read from a `.qdr` file, in Arke's terms.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QdrPreset {
    pub(crate) layout: LayoutPreset,
    pub(crate) tabs: Vec<SessionTab>,
    /// Index into `tabs` of the active tab (the focused view's first tab).
    pub(crate) active: usize,
    pub(crate) col_ratio: f32,
    pub(crate) row_ratio: f32,
    pub(crate) active_quadrant: usize,
    /// Tabs whose folder couldn't be reconstructed (unknown shell location) and were skipped.
    pub(crate) skipped: usize,
    /// Custom pane names from `ArkePaneNameN` extra keys.
    pub(crate) pane_names: Vec<Option<String>>,
    /// Pane colors from `ArkePaneColorN` extra keys.
    pub(crate) pane_colors: Vec<Option<String>>,
}

/// Why a `.qdr` file can't be imported. Display is the reason shown to the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum QdrError {
    #[error("{}", t!("workspaces.qdr_no_folders"))]
    NoFolders,
}

/// Decode `.qdr` bytes: UTF-16LE/BE or UTF-8 with a BOM, else UTF-8 lossy (ANSI files keep
/// their ASCII structure; non-ASCII path bytes may come through mangled).
fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// `%NAME%` expansion; an unknown name is left as written.
fn expand_env(value: &str, folders: &ShellFolders) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        let known = match name.to_ascii_lowercase().as_str() {
            "userprofile" | "home" => folders.profile.as_ref(),
            "windir" | "systemroot" => folders.windows.as_ref(),
            _ => None,
        };
        if let Some(path) = known {
            out.push_str(&path.to_string_lossy());
        } else if let Some(value) = std::env::var_os(name) {
            out.push_str(&value.to_string_lossy());
        } else {
            out.push('%');
            out.push_str(name);
            out.push('%');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// A `shell:` path (name or `::{CLSID}`, optionally with a subpath) as a folder here.
/// `None` when it names nothing known; the caller keeps the text as a fallback path.
fn shell_path(rest: &str, folders: &ShellFolders) -> Option<PathBuf> {
    let (head, tail) = match rest.find(['\\', '/']) {
        Some(ix) => (&rest[..ix], &rest[ix + 1..]),
        None => (rest, ""),
    };
    let name = head
        .trim()
        .trim_start_matches(':')
        .trim_matches(|c| c == '{' || c == '}')
        .to_ascii_lowercase();
    let base = match name.as_str() {
        // This PC, the user files folder, Desktop, Downloads, Documents, Pictures, Music, Videos.
        "20d04fe0-3aea-1069-a2d8-08002b30309d" | "59031a47-3f72-44a7-89c5-5595fe6b30ee" => {
            folders.profile.as_ref()
        }
        "b4bfcc3a-db2c-424c-b029-7fe99a87c641" => folders.desktop.as_ref(),
        "374de290-123f-4565-9164-39c4925e467b" | "088e3905-0323-4b02-9826-5d99428e115f" => {
            folders.downloads.as_ref()
        }
        "fdd39ad0-238f-46af-adb4-6c85480369c7" => folders.documents.as_ref(),
        "33e28130-4e1e-4676-835a-98395c3bcb43" => folders.pictures.as_ref(),
        "4bd8d571-6d19-48d3-be97-422220080e43" => folders.music.as_ref(),
        "18989b1d-99b5-455b-841c-ab7c74e4ddfc" => folders.videos.as_ref(),
        _ => folders.known(&name),
    }?;
    let mut path = base.clone();
    if !tail.is_empty() {
        path.push(tail.replace('/', "\\"));
    }
    Some(path)
}

/// One `Dir` value as a folder path here.
fn folder_path(value: &str, folders: &ShellFolders) -> PathBuf {
    let value = expand_env(value.trim().trim_matches('"'), folders);
    if let Some(rest) = value
        .get(..6)
        .filter(|p| p.eq_ignore_ascii_case("shell:"))
        .map(|_| &value[6..])
    {
        if let Some(path) = shell_path(rest, folders) {
            return path;
        }
        // Unknown shell name: keep the text, so the tab shows what Q-Dir meant instead of
        // silently landing somewhere else.
        return PathBuf::from(value);
    }
    PathBuf::from(value)
}

/// A splitter value as a ratio: ten-thousandths (`5005`), a percent (`50`), or a fraction
/// (`0.5`), clamped to what the quad dividers allow.
fn ratio(value: Option<&str>) -> f32 {
    let parsed = value.and_then(|v| v.trim().parse::<f32>().ok());
    let ratio = match parsed {
        Some(v) if v > 100. => v / 10_000.,
        Some(v) if v > 1. => v / 100.,
        Some(v) => v,
        None => 0.5,
    };
    if ratio.is_finite() {
        ratio.clamp(0.15, 0.85)
    } else {
        0.5
    }
}

fn session_tab(path: PathBuf, quadrant: usize, quad_active: bool) -> SessionTab {
    SessionTab {
        panes: vec![path],
        active_pane: 0,
        ratio: 0.5,
        pinned: false,
        name: None,
        synced: false,
        home: false,
        page: None,
        expanded: Vec::new(),
        searches: Vec::new(),
        quadrant,
        quad_active,
        preview: Vec::new(),
        color: None,
        other: serde_json::Map::new(),
    }
}

/// Percent-decode a `Folder` value back to the binary shell item id list (PIDL) Q-Dir stored.
fn percent_decode(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut ix = 0;
    while ix < bytes.len() {
        if bytes[ix] == b'%'
            && ix + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (
                (bytes[ix + 1] as char).to_digit(16),
                (bytes[ix + 2] as char).to_digit(16),
            )
        {
            out.push((hi * 16 + lo) as u8);
            ix += 3;
        } else {
            out.push(bytes[ix]);
            ix += 1;
        }
    }
    out
}

/// A GUID in a shell item, as `xxxxxxxx-xxxx-...` (the first fields are little-endian).
fn guid_text(bytes: &[u8]) -> Option<String> {
    let b = bytes.get(..16)?;
    Some(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[3],
        b[2],
        b[1],
        b[0],
        b[5],
        b[4],
        b[7],
        b[6],
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15]
    ))
}

/// The UTF-16 string at `offset` in a shell item, up to its NUL.
fn utf16_at(item: &[u8], offset: usize) -> Option<String> {
    let mut units = Vec::new();
    let mut ix = offset;
    while ix + 1 < item.len() {
        let unit = u16::from_le_bytes([item[ix], item[ix + 1]]);
        if unit == 0 {
            break;
        }
        units.push(unit);
        ix += 2;
    }
    let text = String::from_utf16_lossy(&units);
    (!text.is_empty() && text.chars().all(|c| !c.is_control())).then_some(text)
}

/// A file-system shell item's long name: the extension block after the 8.3 name (at offset
/// 14) carries it in UTF-16; the 8.3 name is the fallback.
fn fs_item_name(item: &[u8]) -> Option<String> {
    let short_end = item.iter().skip(14).position(|b| *b == 0).map(|p| p + 14)?;
    let mut ext = short_end + 1;
    if ext % 2 == 1 {
        ext += 1;
    }
    if let Some(long) = utf16_at(item, ext + 42)
        && !long.contains(['\\', '/'])
    {
        return Some(long);
    }
    let short = String::from_utf8_lossy(&item[14..short_end]).into_owned();
    (!short.is_empty()).then_some(short)
}

/// Reconstruct the folder a binary PIDL points at: This PC / known-folder GUIDs, a drive
/// item, then file-system items by their long names. `None` for a location with no folder
/// path here (the tab is skipped and counted, never guessed).
fn pidl_path(bytes: &[u8], folders: &ShellFolders) -> Option<PathBuf> {
    let mut path: Option<PathBuf> = None;
    let mut offset = 0;
    while offset + 2 <= bytes.len() {
        let cb = usize::from(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]));
        if cb == 0 {
            break;
        }
        let item = bytes.get(offset..offset + cb)?;
        if item.len() < 3 {
            return None;
        }
        match item[2] {
            // Root / known folder: a GUID at offset 4.
            0x1f | 0x2e => {
                let guid = guid_text(&item[4..])?;
                if guid == "20d04fe0-3aea-1069-a2d8-08002b30309d" {
                    // This PC itself; a following known folder or drive says more.
                    path.clone_from(&folders.profile);
                } else if let Some(known) = shell_path(&format!(":::{{{guid}}}"), folders) {
                    path = Some(known);
                } else if path.is_none() {
                    return None;
                }
            }
            // A drive (`C:\` as an ANSI name at offset 3).
            0x2f => {
                let name: String = item[3..]
                    .iter()
                    .take_while(|b| **b != 0)
                    .map(|b| *b as char)
                    .collect();
                if name.is_empty() {
                    return None;
                }
                path = Some(PathBuf::from(name));
            }
            // A folder (0x31) or file (0x32) by name.
            0x31 | 0x32 => {
                let name = fs_item_name(item)?;
                path.as_mut()?.push(name);
            }
            // Anything else (network places and the like): a UNC path in UTF-16 inside the
            // item is the one shape worth keeping.
            _ => {
                let mut found = None;
                for start in (0..item.len().saturating_sub(4)).step_by(2) {
                    if let Some(text) = utf16_at(item, start)
                        && text.starts_with("\\\\")
                    {
                        found = Some(text);
                        break;
                    }
                }
                match found {
                    Some(unc) => path = Some(PathBuf::from(unc)),
                    None if path.is_none() => return None,
                    None => {}
                }
            }
        }
        offset += cb;
    }
    path
}

/// One `Folder` value: a percent-encoded PIDL, sometimes with `&ViewMode...` parameters
/// after it (the active view's entry carries them).
fn folder_value_path(value: &str, folders: &ShellFolders) -> Option<PathBuf> {
    let encoded = value.split('&').next().unwrap_or(value);
    pidl_path(&percent_decode(encoded), folders)
}

/// Merge real-export `Folder` entries into `views`; returns (skipped, active index per view).
fn merge_folder_views(
    views: &mut [Vec<PathBuf>; 4],
    folder_slots: &[Vec<Option<String>>; 4],
    folder_active: &[Option<String>; 4],
    folders: &ShellFolders,
) -> (usize, [Option<usize>; 4]) {
    let mut skipped = 0;
    let mut active_in_view: [Option<usize>; 4] = Default::default();
    for view in 0..4 {
        if folder_active[view].is_none() && folder_slots[view].iter().all(Option::is_none) {
            continue;
        }
        let mut tabs: Vec<Option<PathBuf>> = folder_slots[view]
            .iter()
            .map(|slot| {
                slot.as_ref().map(|value| {
                    let path = folder_value_path(value, folders);
                    if path.is_none() {
                        skipped += 1;
                    }
                    path
                })
            })
            .map(Option::flatten)
            .collect();
        if let Some(active) = &folder_active[view] {
            match folder_value_path(active, folders) {
                Some(path) => {
                    // The active tab sits at the gap in the indices, or last.
                    let at = tabs.iter().position(Option::is_none).unwrap_or(tabs.len());
                    if at == tabs.len() {
                        tabs.push(Some(path));
                    } else {
                        tabs[at] = Some(path);
                    }
                    active_in_view[view] =
                        Some(tabs[..=at].iter().filter(|tab| tab.is_some()).count() - 1);
                }
                None => skipped += 1,
            }
        }
        views[view] = tabs.into_iter().flatten().collect();
    }
    (skipped, active_in_view)
}

/// One `FolderN` / `FolderN_M` entry into the slot/active tables.
fn collect_folder(
    key: &str,
    value: &str,
    folder_slots: &mut [Vec<Option<String>>; 4],
    folder_active: &mut [Option<String>; 4],
) {
    let rest = &key["folder".len()..];
    let (view, slot) = match rest.split_once('_') {
        Some((view, slot)) => (view.parse::<usize>(), slot.parse::<usize>().map(Some)),
        None => (rest.parse::<usize>(), Ok(None)),
    };
    if let (Ok(view), Ok(slot)) = (view, slot)
        && (1..=4).contains(&view)
    {
        match slot {
            Some(slot) if slot < MAX_TABS_PER_VIEW => {
                let tabs = &mut folder_slots[view - 1];
                if tabs.len() <= slot {
                    tabs.resize_with(slot + 1, || None);
                }
                tabs[slot] = Some(value.to_owned());
            }
            Some(_) => {}
            None => folder_active[view - 1] = Some(value.to_owned()),
        }
    }
}

/// Parse a `.qdr` file. Unknown keys, comments, sections and Q-Dir-only settings are ignored;
/// a file with no `Dir` folders at all is an error, anything else imports best-effort.
#[expect(clippy::too_many_lines, reason = "one pass over the file's keys")]
pub(crate) fn parse(bytes: &[u8], folders: &ShellFolders) -> Result<QdrPreset, QdrError> {
    let text = decode(bytes);
    // view -> tab slot -> path text
    let mut views: [Vec<Option<String>>; 4] = Default::default();
    let mut focus = 0usize;
    let mut view_mode: Option<i64> = None;
    let mut arke_layout: Option<LayoutPreset> = None;
    let mut sp: [Option<String>; 3] = Default::default();
    // Real Q-Dir exports: FolderN is the view's active tab, FolderN_M its other tabs at
    // their original indices (the active index is the gap, or past the end).
    let mut folder_slots: [Vec<Option<String>>; 4] = Default::default();
    let mut folder_active: [Option<String>; 4] = Default::default();
    let mut pane_names: [Option<String>; 4] = Default::default();
    let mut pane_colors: [Option<String>; 4] = Default::default();
    let mut tab_colors: [Vec<Option<TabColor>>; 4] = Default::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with(';')
            || line.starts_with('#')
            || (line.starts_with('[') && line.ends_with(']'))
        {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        // A trailing comment (`Dir1=shell:Desktop ;the desktop`); a path's own `;` without
        // the space before it is kept.
        let value = value
            .split_once(" ;")
            .map_or(value, |(value, _)| value)
            .trim();
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "focus" => {
                if let Ok(n) = value.parse::<usize>() {
                    focus = n.min(3);
                }
            }
            "viewmode" => view_mode = value.parse().ok(),
            "arkelayout" => {
                arke_layout = match value.to_ascii_lowercase().as_str() {
                    "classic_single" => Some(LayoutPreset::ClassicSingle),
                    "classic_dual" => Some(LayoutPreset::ClassicDual),
                    "dual_columns" => Some(LayoutPreset::DualColumns),
                    "triple_left" => Some(LayoutPreset::TripleLeft),
                    "triple_right" => Some(LayoutPreset::TripleRight),
                    "triple_columns" => Some(LayoutPreset::TripleColumns),
                    "quad_grid" | "quad_2x2" => Some(LayoutPreset::QuadGrid),
                    "quad_columns" => Some(LayoutPreset::QuadColumns),
                    _ => None,
                };
            }
            _ if key.starts_with("arkepanename") => {
                if let Ok(view) = key["arkepanename".len()..].parse::<usize>()
                    && (1..=4).contains(&view)
                {
                    pane_names[view - 1] = Some(value.to_owned());
                }
            }
            _ if key.starts_with("arkepanecolor") => {
                if let Ok(view) = key["arkepanecolor".len()..].parse::<usize>()
                    && (1..=4).contains(&view)
                    && crate::settings::PaneColor::parse(value).is_some()
                {
                    pane_colors[view - 1] = Some(value.to_owned());
                }
            }
            _ if key.starts_with("arketabcolor") => {
                // ArkeTabColor{view}_{slot}=red, aligned with the Dir slots.
                if let Some((view, slot)) = key["arketabcolor".len()..].split_once('_')
                    && let (Ok(view), Ok(slot)) = (view.parse::<usize>(), slot.parse::<usize>())
                    && (1..=4).contains(&view)
                    && slot < MAX_TABS_PER_VIEW
                {
                    let colors = &mut tab_colors[view - 1];
                    if colors.len() <= slot {
                        colors.resize_with(slot + 1, || None);
                    }
                    colors[slot] = TabColor::from_api_name(&value.to_ascii_lowercase());
                }
            }
            "sp0" | "sp1" | "sp2" => {
                let ix = key.as_bytes()[2] - b'0';
                sp[usize::from(ix)] = Some(value.to_owned());
            }
            _ if key.starts_with("folder") => {
                collect_folder(&key, value, &mut folder_slots, &mut folder_active);
            }
            _ => {
                // dirN (first tab) and dirN_M (further tabs), N in 1..=4, M in 1..=15.
                let Some(rest) = key.strip_prefix("dir") else {
                    continue;
                };
                let (view, slot) = match rest.split_once('_') {
                    Some((view, slot)) => (view.parse::<usize>(), slot.parse::<usize>()),
                    None => (rest.parse::<usize>(), Ok(0)),
                };
                if let (Ok(view), Ok(slot)) = (view, slot)
                    && (1..=4).contains(&view)
                    && slot < MAX_TABS_PER_VIEW
                {
                    let tabs = &mut views[view - 1];
                    if tabs.len() <= slot {
                        tabs.resize_with(slot + 1, || None);
                    }
                    tabs[slot] = Some(value.to_owned());
                }
            }
        }
    }
    let mut views: [Vec<PathBuf>; 4] = views.map(|tabs| {
        tabs.into_iter()
            .flatten()
            .map(|v| folder_path(&v, folders))
            .collect()
    });
    let (skipped, active_in_view) =
        merge_folder_views(&mut views, &folder_slots, &folder_active, folders);
    if views.iter().all(Vec::is_empty) {
        return Err(QdrError::NoFolders);
    }
    Ok(build_preset(
        views,
        view_mode,
        arke_layout,
        focus,
        sp,
        skipped,
        active_in_view,
        pane_names,
        pane_colors,
        tab_colors,
    ))
}

/// Layout and tabs from the four views' folders.
#[expect(clippy::too_many_arguments, reason = "the parsed file, field by field")]
fn build_preset(
    views: [Vec<PathBuf>; 4],
    view_mode: Option<i64>,
    arke_layout: Option<LayoutPreset>,
    focus: usize,
    sp: [Option<String>; 3],
    skipped: usize,
    active_in_view: [Option<usize>; 4],
    pane_names: [Option<String>; 4],
    pane_colors: [Option<String>; 4],
    tab_colors: [Vec<Option<TabColor>>; 4],
) -> QdrPreset {
    let used = views.iter().filter(|tabs| !tabs.is_empty()).count();
    // ViewMode 0 is Q-Dir's four views; the rest of the enum is unpublished, so the number
    // of views with folders decides (Arke's own ArkeLayout key wins when present).
    let layout = arke_layout.unwrap_or(match (view_mode, used) {
        (Some(0), _) => LayoutPreset::QuadGrid,
        (_, 1) => LayoutPreset::ClassicSingle,
        (_, 2) => LayoutPreset::DualColumns,
        (_, 3) => LayoutPreset::TripleColumns,
        _ => LayoutPreset::QuadGrid,
    });
    let mut tabs = Vec::new();
    let mut active = 0;
    if layout == LayoutPreset::ClassicDual && views[2].is_empty() && views[3].is_empty() {
        // Two views side by side become one split tab per pair of first tabs; further tabs
        // of each view stay tabs of their own, in their quadrant for a later quad.
        let mut left = views[0].iter();
        let mut right = views[1].iter();
        if let (Some(first), Some(second)) = (left.next(), right.next()) {
            let mut tab = session_tab(first.clone(), 0, true);
            tab.panes.push(second.clone());
            tabs.push(tab);
        }
        for path in left {
            tabs.push(session_tab(path.clone(), 0, false));
        }
        for path in right {
            tabs.push(session_tab(path.clone(), 1, false));
        }
    } else {
        for (quadrant, paths) in views.iter().enumerate() {
            let active_ix = active_in_view[quadrant].unwrap_or(0);
            for (ix, path) in paths.iter().enumerate() {
                if quadrant == focus && ix == active_ix {
                    active = tabs.len();
                }
                let mut tab = session_tab(path.clone(), quadrant, ix == active_ix);
                tab.color = tab_colors[quadrant].get(ix).copied().flatten();
                tabs.push(tab);
            }
        }
    }
    QdrPreset {
        layout,
        tabs,
        active,
        col_ratio: ratio(sp[0].as_deref()),
        row_ratio: ratio(sp[1].as_deref()),
        active_quadrant: focus,
        skipped,
        pane_names: pane_names.to_vec(),
        pane_colors: pane_colors.to_vec(),
    }
}

/// Render a preset as `.qdr` text Q-Dir can open. `DirN` is each view's active tab (see the
/// module note); at most 16 tabs per view are written.
#[expect(
    clippy::too_many_arguments,
    reason = "one preset, as save_layout takes it"
)]
pub(crate) fn render(
    layout: LayoutPreset,
    tabs: &[SessionTab],
    active: usize,
    col_ratio: f32,
    row_ratio: f32,
    active_quadrant: usize,
    pane_names: &[Option<String>],
    pane_colors: &[Option<String>],
    folders: &ShellFolders,
) -> String {
    // View -> its tab paths (with color marks), active first.
    let mut views: [Vec<(PathBuf, Option<TabColor>)>; 4] = Default::default();
    if layout == LayoutPreset::ClassicDual {
        for (ix, tab) in tabs.iter().enumerate() {
            for (pane, path) in tab.panes.iter().enumerate().take(2) {
                let view = &mut views[pane];
                if ix == active {
                    view.insert(0, (path.clone(), tab.color));
                } else {
                    view.push((path.clone(), tab.color));
                }
            }
        }
    } else {
        for (ix, tab) in tabs.iter().enumerate() {
            let quadrant = if layout.is_quad() {
                tab.quadrant.min(3)
            } else {
                0
            };
            let Some(path) = tab.panes.first() else {
                continue;
            };
            let view = &mut views[quadrant];
            if tab.quad_active || ix == active {
                view.insert(0, (path.clone(), tab.color));
            } else {
                view.push((path.clone(), tab.color));
            }
        }
    }
    // Q-Dir's ViewMode enum is unpublished: three-pane layouts write 0 (its
    // four-view mode) and ArkeLayout carries the exact layout for Arke.
    let view_mode = match layout {
        LayoutPreset::ClassicDual | LayoutPreset::DualColumns => 2,
        LayoutPreset::ClassicSingle => 1,
        _ => 0,
    };
    let sp = |ratio: f32| (ratio.clamp(0.15, 0.85) * 10_000.).round() as i64;
    let mut out = String::new();
    out.push_str("Q-Dir Version=7.84\n");
    let _ = writeln!(out, "ViewMode={view_mode}");
    let _ = writeln!(out, "ArkeLayout={}", layout.api_name());
    for (view, name) in pane_names.iter().enumerate().take(4) {
        if let Some(name) = name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            let _ = writeln!(out, "ArkePaneName{}={name}", view + 1);
        }
    }
    for (view, color) in pane_colors.iter().enumerate().take(4) {
        if let Some(color) = color
            .as_deref()
            .filter(|c| crate::settings::PaneColor::parse(c).is_some())
        {
            let _ = writeln!(out, "ArkePaneColor{}={color}", view + 1);
        }
    }
    for (view, paths) in views.iter().enumerate() {
        for (slot, (path, color)) in paths.iter().take(MAX_TABS_PER_VIEW).enumerate() {
            let key = if slot == 0 {
                format!("Dir{}", view + 1)
            } else {
                format!("Dir{}_{slot}", view + 1)
            };
            let value = folders
                .shell_name(path)
                .map_or_else(|| path.to_string_lossy().into_owned(), str::to_owned);
            let _ = writeln!(out, "{key}={value}");
            if let Some(color) = color {
                let _ = writeln!(out, "ArkeTabColor{}_{slot}={}", view + 1, color.api_name());
            }
        }
    }
    out.push_str("windowplacement=0;0;1200;800|sw=1\n");
    let _ = writeln!(out, "SP0={}", sp(col_ratio));
    let _ = writeln!(out, "SP1={}", sp(row_ratio));
    let _ = writeln!(out, "SP2={}", sp(col_ratio));
    out.push_str("SPT=2000\n");
    out.push_str("tree_mode=0\n");
    out.push_str("Vorschau=0\n");
    let _ = writeln!(out, "Focus={}", active_quadrant.min(3));
    out.push_str("useTreeColor=0\nuseColor=0\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders() -> ShellFolders {
        ShellFolders {
            profile: Some(PathBuf::from(r"C:\Users\hu")),
            desktop: Some(PathBuf::from(r"C:\Users\hu\Desktop")),
            downloads: Some(PathBuf::from(r"C:\Users\hu\Downloads")),
            documents: Some(PathBuf::from(r"C:\Users\hu\Documents")),
            pictures: Some(PathBuf::from(r"C:\Users\hu\Pictures")),
            music: Some(PathBuf::from(r"C:\Users\hu\Music")),
            videos: Some(PathBuf::from(r"C:\Users\hu\Videos")),
            windows: Some(PathBuf::from(r"C:\Windows")),
        }
    }

    /// SoftwareOK's FAQ example, as published.
    const FAQ: &str = "\
Q-Dir Version=7.84\n\
ViewMode=0\n\
Dir1=shell:UsersFilesFolder ;Tab in top left view\n\
Dir1_1=shell:windows\n\
Dir2=c:\\\n\
Dir2_1=shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\n\
Dir3=shell:MyComputerFolder\n\
Dir4=shell:desktop\n\
windowplacement=0;0;800;600|sw=3\n\
SP0=5005\nSP1=5003\nSP2=5003\nSPT=2000\ntree_mode=0\nVorschau=0\nFocus=0\nuseTreeColor=0\nuseColor=0\n";

    #[test]
    fn the_faq_example_imports_as_a_quad() {
        let preset = parse(FAQ.as_bytes(), &folders()).unwrap();
        assert_eq!(preset.layout, LayoutPreset::QuadGrid);
        let paths: Vec<(usize, PathBuf)> = preset
            .tabs
            .iter()
            .map(|t| (t.quadrant, t.panes[0].clone()))
            .collect();
        assert_eq!(
            paths,
            [
                (0, PathBuf::from(r"C:\Users\hu")),
                (0, PathBuf::from(r"C:\Windows")),
                (1, PathBuf::from(r"c:\")),
                (1, PathBuf::from(r"C:\Users\hu")),
                (2, PathBuf::from(r"C:\Users\hu")),
                (3, PathBuf::from(r"C:\Users\hu\Desktop")),
            ]
        );
        assert!(preset.tabs[0].quad_active && preset.tabs[2].quad_active);
        assert_eq!(preset.active, 0);
        assert!((preset.col_ratio - 0.5005).abs() < 0.001);
    }

    #[test]
    fn tabs_focus_ratios_and_env_expand() {
        let text = "\
; a comment\n\
[Favorite]\n\
dir1=D:\\one\n\
DIR1_2=D:\\three\n\
Dir1_1=%USERPROFILE%\\Documents\n\
Dir2=shell:Downloads\\sub\n\
Focus=9\n\
SP0=99999\n\
SP1=10\n\
UnknownKey=whatever\n";
        let preset = parse(text.as_bytes(), &folders()).unwrap();
        assert_eq!(preset.layout, LayoutPreset::DualColumns);
        assert_eq!(preset.tabs.len(), 4);
        let tab_info: Vec<(usize, bool, Vec<String>)> = preset
            .tabs
            .iter()
            .map(|tab| {
                (
                    tab.quadrant,
                    tab.quad_active,
                    tab.panes
                        .iter()
                        .map(|pane| pane.to_string_lossy().replace('\\', "/"))
                        .collect(),
                )
            })
            .collect();
        assert_eq!(
            tab_info,
            [
                (0, true, vec!["D:/one".to_owned()]),
                (0, false, vec!["C:/Users/hu/Documents".to_owned()]),
                (0, false, vec!["D:/three".to_owned()]),
                (1, true, vec!["C:/Users/hu/Downloads/sub".to_owned()]),
            ]
        );
        assert_eq!(preset.active_quadrant, 3, "Focus is clamped");
        assert!((preset.col_ratio - 0.85).abs() < f32::EPSILON);
        assert!((preset.row_ratio - 0.15).abs() < f32::EPSILON);
    }

    #[test]
    fn utf16_and_bad_files() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "Dir1=C:\\a\nFocus=0\n".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let preset = parse(&bytes, &folders()).unwrap();
        assert_eq!(preset.layout, LayoutPreset::ClassicSingle);
        assert_eq!(preset.tabs[0].panes, [PathBuf::from(r"C:\a")]);

        assert_eq!(
            parse(b"ViewMode=0\nFocus=1\n", &folders()),
            Err(QdrError::NoFolders)
        );
        assert_eq!(parse(b"", &folders()), Err(QdrError::NoFolders));
        assert_eq!(
            parse(&[0xFF, 0x00, 0xFE], &folders()),
            Err(QdrError::NoFolders)
        );
    }

    /// A synthetic percent-encoded PIDL: This PC, drive C:\\, then folders by long name.
    fn synthetic_pidl(names: &[&str]) -> String {
        fn item(kind: u8, body: &[u8]) -> Vec<u8> {
            let mut out = ((body.len() + 3) as u16).to_le_bytes().to_vec();
            out.push(kind);
            out.extend_from_slice(body);
            out
        }
        let mut bytes = Vec::new();
        // This PC GUID, little-endian fields.
        let guid: [u8; 16] = [
            0xe0, 0x4f, 0xd0, 0x20, 0xea, 0x3a, 0x69, 0x10, 0xa2, 0xd8, 0x08, 0x00, 0x2b, 0x30,
            0x30, 0x9d,
        ];
        let mut root = vec![0x50];
        root.extend_from_slice(&guid);
        bytes.extend(item(0x1f, &root));
        bytes.extend(item(
            0x2f,
            b"C:\\\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        ));
        for name in names {
            let mut body = vec![0u8; 11];
            body.extend_from_slice(b"SHORT~1\0");
            body.extend(vec![0u8; 42]);
            for unit in name.encode_utf16() {
                body.extend_from_slice(&unit.to_le_bytes());
            }
            body.extend_from_slice(&[0, 0]);
            bytes.extend(item(0x31, &body));
        }
        bytes.extend_from_slice(&[0, 0]);
        bytes.iter().fold(String::new(), |mut out, b| {
            let _ = write!(out, "%{b:02X}");
            out
        })
    }

    #[test]
    fn folder_pidl_format_imports() {
        let folders = folders();
        // View 1: active Folder1 sits in the index gap (slot 1); view 2: active last.
        let text = format!(
            "Q-Dir Version=11.73.1\nViewMode=0\nFocus=1\nSP0=6000\n\
             Folder1={}&ViewModeFlags1=1&ViewMode1=4&UNICODE=1\n\
             Folder1_0={}\nFolder1_2={}\n\
             Folder2={}\nFolder2_0={}\n",
            synthetic_pidl(&["Work", "Active One"]),
            synthetic_pidl(&["First"]),
            synthetic_pidl(&["Third"]),
            synthetic_pidl(&["Last Active"]),
            synthetic_pidl(&["Other"]),
        );
        let mut bytes = vec![0xff, 0xfe];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let preset = parse(&bytes, &folders).expect("folder format parses");
        assert_eq!(preset.layout, LayoutPreset::QuadGrid);
        assert_eq!(preset.active_quadrant, 1);
        let paths: Vec<String> = preset
            .tabs
            .iter()
            .map(|tab| tab.panes[0].to_string_lossy().replace('\\', "/"))
            .collect();
        // A drive item is `C:\`: pushing a folder gives `C:\First` on Windows, but on
        // other platforms the backslash is part of the name (`C:\/First`).
        let root = if cfg!(windows) { "C:/" } else { "C://" };
        assert_eq!(
            paths,
            [
                format!("{root}First"),
                format!("{root}Work/Active One"),
                format!("{root}Third"),
                format!("{root}Other"),
                format!("{root}Last Active"),
            ]
        );
        let active: Vec<bool> = preset.tabs.iter().map(|tab| tab.quad_active).collect();
        assert_eq!(active, [false, true, false, false, true]);
        assert_eq!(preset.skipped, 0);
    }

    /// A real Q-Dir export, checked by hand: `ARKE_QDR_FIXTURE=path cargo test qdr_real`.
    /// Prints only counts, never the paths in the file.
    #[test]
    #[ignore = "needs a real .qdr file via ARKE_QDR_FIXTURE"]
    #[expect(clippy::print_stderr, reason = "counts for a hand-run check")]
    fn qdr_real_file_imports() {
        let path = std::env::var("ARKE_QDR_FIXTURE").expect("ARKE_QDR_FIXTURE set");
        let bytes = std::fs::read(path).expect("fixture readable");
        let preset = parse(&bytes, &ShellFolders::from_env()).expect("real file parses");
        let per_quadrant: Vec<usize> = (0..4)
            .map(|q| preset.tabs.iter().filter(|tab| tab.quadrant == q).count())
            .collect();
        eprintln!(
            "layout={:?} tabs={} per_quadrant={per_quadrant:?} skipped={} active_quadrant={}",
            preset.layout,
            preset.tabs.len(),
            preset.skipped,
            preset.active_quadrant
        );
        assert!(!preset.tabs.is_empty());
    }

    #[test]
    fn export_import_round_trips() {
        let mut tabs = vec![
            session_tab(PathBuf::from(r"C:\a"), 0, false),
            session_tab(PathBuf::from(r"C:\b"), 0, true),
            session_tab(PathBuf::from(r"C:\Users\hu\Desktop"), 1, true),
            session_tab(PathBuf::from(r"D:\c"), 2, true),
            session_tab(PathBuf::from(r"E:\d"), 3, true),
        ];
        tabs[0].quad_active = false;
        let text = render(
            LayoutPreset::QuadColumns,
            &tabs,
            1,
            0.4,
            0.6,
            2,
            &[],
            &[
                Some("#BD93F9".to_owned()),
                None,
                Some("grad:#8BE9FD:#9580FF:right".to_owned()),
            ],
            &folders(),
        );
        assert!(text.contains("Dir1=C:\\b\n"), "active tab first: {text}");
        assert!(text.contains("Dir1_1=C:\\a\n"));
        assert!(text.contains("Dir2=shell:Desktop\n"));
        assert!(text.contains("ArkeLayout=quad_columns\n"));
        assert!(text.contains("ArkePaneColor1=#BD93F9\n"));
        assert!(text.contains("ArkePaneColor3=grad:#8BE9FD:#9580FF:right\n"));
        let back = parse(text.as_bytes(), &folders()).unwrap();
        assert_eq!(back.layout, LayoutPreset::QuadColumns);
        assert_eq!(back.active_quadrant, 2);
        assert_eq!(back.pane_colors[0].as_deref(), Some("#BD93F9"));
        assert_eq!(
            back.pane_colors[2].as_deref(),
            Some("grad:#8BE9FD:#9580FF:right")
        );
        assert!((back.col_ratio - 0.4).abs() < 0.001);
        assert!((back.row_ratio - 0.6).abs() < 0.001);
        let paths: Vec<PathBuf> = back.tabs.iter().map(|t| t.panes[0].clone()).collect();
        assert_eq!(
            paths,
            [
                PathBuf::from(r"C:\b"),
                PathBuf::from(r"C:\a"),
                PathBuf::from(r"C:\Users\hu\Desktop"),
                PathBuf::from(r"D:\c"),
                PathBuf::from(r"E:\d"),
            ]
        );
        assert_eq!(back.tabs[back.active].panes, [PathBuf::from(r"D:\c")]);
    }
}
