// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Where Arke-Q keeps its files: the one place that reads the variables naming the user's
//! folders for programs, and adds Arke-Q's own folder to them. The folder is Arke-Q's alone
//! (`Arke-Q` / `arke-q`), never upstream Arke's (`Arke` / `arke`), so the two programs can run
//! side by side without sharing settings, sessions, workspaces, caches or logs.
//!
//! - **Roaming**: what the user would want on another PC: settings (with the session), saved
//!   workspaces (the folder presets), the shelf, folder views, search history, trusted host
//!   keys. `%APPDATA%\Arke-Q` on Windows, `$XDG_CONFIG_HOME/arke-q` (`~/.config/arke-q`)
//!   elsewhere.
//! - **Local**: what belongs to this PC: the log, recycle bin usage records.
//!   `%LOCALAPPDATA%\Arke-Q` on Windows, `$XDG_STATE_HOME/arke-q` (`~/.local/state/arke-q`)
//!   elsewhere.
//! - **Cache**: what Arke-Q rebuilds: the search index, thumbnails, menu pictures, downloaded
//!   updates. The local folder on Windows, `$XDG_CACHE_HOME/arke-q` (`~/.cache/arke-q`)
//!   elsewhere.
//! - **Temp** (`%TEMP%\Arke-Q`, `$TMPDIR/arke-q`): downloads from remote places.
//!
//! **Migration** ([`migrate_legacy_roaming`]): an Arke-Q from before this split kept its roaming
//! files in upstream Arke's folder. On the first start after the split the roaming files are
//! *copied* (never moved, never overwriting a file Arke-Q already has) from the old folder to
//! the new one, so sessions and presets survive; the old folder is left exactly as it was for
//! upstream Arke, and from then on the two never share a file again. Local and cache files are
//! not copied: they are rebuilt, and copying downloaded updates could install upstream Arke
//! over Arke-Q.
//!
//! The variables are read on every call, never cached, so a process started with them pointing at
//! a temp profile (the live checks and the crash log test do this) keeps all of its files there.
//! Every function gives `None` when the variable isn't set (elsewhere than on Windows: when
//! neither it nor `$HOME` is, as the XDG spec falls back to `$HOME`), and does no file system
//! access after the first call (see below), so it is safe to call from any thread. Callers that
//! must stay out of the real profile in tests (`cfg!(test)`) check that themselves.
//!
//! **Portable mode** (#345): when a file named `portable` or a folder named `data-arke-q` sits
//! next to Arke-Q's executable, every file above (the roaming, local and cache ones) goes in
//! that folder instead, side by side, and the variables are not looked at. A pre-split `data`
//! folder also turns it on, and its roaming files are migrated out of it (above). That is found once per
//! process (a look at two names in the executable's folder, on the first call), since it doesn't
//! move while it runs. [`portable_dir`] says whether it is on; what else portable mode turns off
//! is the app's to decide.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Arke-Q's display name: window titles, the tray, About, shortcuts.
pub const APP_NAME: &str = "Arke-Q";

/// The folder name under each root.
#[cfg(windows)]
pub const APP_DIR: &str = "Arke-Q";
/// The folder name under each root.
#[cfg(not(windows))]
pub const APP_DIR: &str = "arke-q";

/// Upstream Arke's folder name under each root, where an Arke-Q from before the identity split
/// kept its files too: read once by [`migrate_legacy_roaming`], never written.
#[cfg(windows)]
pub const LEGACY_APP_DIR: &str = "Arke";
/// Upstream Arke's folder name under each root (see the Windows one).
#[cfg(not(windows))]
pub const LEGACY_APP_DIR: &str = "arke";

/// The roaming root itself (`%APPDATA%`, `$XDG_CONFIG_HOME`), for what lives outside Arke's
/// folder, like the Start menu shortcuts.
pub fn roaming_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        xdg_root("XDG_CONFIG_HOME", ".config")
    }
}

/// The local root itself (`%LOCALAPPDATA%`, `$XDG_STATE_HOME`), for what lives outside Arke's
/// folder, like other programs' install folders.
pub(crate) fn local_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        xdg_root("XDG_STATE_HOME", ".local/state")
    }
}

/// The cache root itself: the local root on Windows, `$XDG_CACHE_HOME` elsewhere.
fn cache_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        local_root()
    }
    #[cfg(not(windows))]
    {
        xdg_root("XDG_CACHE_HOME", ".cache")
    }
}

/// An XDG base directory: `$var`, or `fallback` in the home folder when it isn't set.
#[cfg(not(windows))]
fn xdg_root(var: &str, fallback: &str) -> Option<PathBuf> {
    xdg_root_of(std::env::var_os(var), std::env::var_os("HOME"), fallback)
}

/// [`xdg_root`] from the values read. A relative `value` counts as unset, as the spec says.
#[cfg(not(windows))]
fn xdg_root_of(
    value: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    fallback: &str,
) -> Option<PathBuf> {
    value
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| {
            home.filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(fallback))
        })
}

/// The user's home folder: `%USERPROFILE%` on Windows, `$HOME` elsewhere. The root of the system
/// drive (or of the file system) when the variable isn't set.
pub fn home() -> PathBuf {
    #[cfg(windows)]
    let (var, root) = ("USERPROFILE", "C:\\");
    #[cfg(not(windows))]
    let (var, root) = ("HOME", "/");
    std::env::var_os(var).map_or_else(|| PathBuf::from(root), PathBuf::from)
}

/// This program's exe, for starting it again or naming it to the system: where it is now, when it
/// was renamed or moved on its drive while it runs (Windows, `windows/own_exe.rs`), else the path
/// it was started from. Elsewhere the system follows the move itself.
///
/// # Errors
/// As `std::env::current_exe`.
pub fn own_exe() -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    {
        crate::windows::own_exe::path()
    }
    #[cfg(not(windows))]
    {
        std::env::current_exe()
    }
}

/// The folder next to `Arke-Q.exe` that holds everything in portable mode. Not plain `data`:
/// an Arke and an Arke-Q dropped in one folder must not share it.
pub const PORTABLE_DATA_DIR: &str = "data-arke-q";

/// The portable folder before the identity split, upstream Arke's name for it: an Arke-Q that
/// finds one (and no [`PORTABLE_DATA_DIR`] yet) is portable and migrates out of it.
const LEGACY_PORTABLE_DATA_DIR: &str = "data";

/// Names of the marker file that turns portable mode on without a `data` folder (the second for
/// a file Explorer shows without its extension).
const PORTABLE_MARKERS: [&str; 2] = ["portable", "portable.txt"];

/// The `data` folder next to `arke.exe` when this copy is portable, `None` otherwise. Found on
/// the first call.
pub fn portable_dir() -> Option<&'static Path> {
    static PORTABLE: OnceLock<Option<PathBuf>> = OnceLock::new();
    PORTABLE
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            detect_portable(exe.parent()?)
        })
        .as_deref()
}

/// Whether this copy of Arke keeps its files next to its exe.
pub fn is_portable() -> bool {
    portable_dir().is_some()
}

/// `exe_dir\data-arke-q` when `exe_dir` has that folder, a `portable` marker file, or the
/// pre-split `data` folder (whose roaming files [`migrate_legacy_roaming`] then copies over).
pub fn detect_portable(exe_dir: &Path) -> Option<PathBuf> {
    let data = exe_dir.join(PORTABLE_DATA_DIR);
    let marked = data.is_dir()
        || exe_dir.join(LEGACY_PORTABLE_DATA_DIR).is_dir()
        || PORTABLE_MARKERS.iter().any(|m| exe_dir.join(m).is_file());
    marked.then_some(data)
}

/// Arke's roaming folder, or the portable `data` folder.
pub(crate) fn roaming_dir() -> Option<PathBuf> {
    roaming_dir_in(portable_dir())
}

/// Arke's local folder, or the portable `data` folder.
pub fn local_dir() -> Option<PathBuf> {
    local_dir_in(portable_dir())
}

/// Every folder Arke keeps its own files in (roaming, local, cache; one `data` folder when
/// portable), each once: what Arke writes there while it runs is left out of the search index.
pub fn own_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in [roaming_dir(), local_dir(), cache_dir()]
        .into_iter()
        .flatten()
    {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Arke's cache folder, or the portable `data` folder.
fn cache_dir() -> Option<PathBuf> {
    match portable_dir() {
        Some(data) => Some(data.to_path_buf()),
        None => cache_root().map(|root| root.join(APP_DIR)),
    }
}

fn roaming_dir_in(portable: Option<&Path>) -> Option<PathBuf> {
    match portable {
        Some(data) => Some(data.to_path_buf()),
        None => roaming_root().map(|root| root.join(APP_DIR)),
    }
}

fn local_dir_in(portable: Option<&Path>) -> Option<PathBuf> {
    match portable {
        Some(data) => Some(data.to_path_buf()),
        None => local_root().map(|root| root.join(APP_DIR)),
    }
}

/// `<name>` in the roaming folder: a file next to the settings.
pub fn roaming_file(name: &str) -> Option<PathBuf> {
    roaming_dir().map(|dir| dir.join(name))
}

/// `<name>` in the local folder.
pub(crate) fn local_file(name: &str) -> Option<PathBuf> {
    local_dir().map(|dir| dir.join(name))
}

/// `<name>` in the cache folder.
fn cache_file(name: &str) -> Option<PathBuf> {
    cache_dir().map(|dir| dir.join(name))
}

/// The marker written into the roaming folder once [`migrate_legacy_roaming`] has run, so a
/// file the user later deletes in Arke-Q is not resurrected from the old folder on every start.
const MIGRATED_MARKER: &str = ".arke-q-migrated";

/// Top-level files that are *not* migrated. The folder handler's backup records the registry
/// as upstream Arke found it, and Arke-Q must take its own backup before its first write
/// rather than restore upstream's. The rest are local/cache files, which only share the
/// folder in portable mode: they are rebuilt, and a copied downloaded update could install
/// upstream Arke over Arke-Q.
const NOT_MIGRATED: [&str; 10] = [
    "folder-handler-backup.json",
    "arke.log",
    "index.bin",
    "thumbs",
    "updates",
    "menu-icons.bin",
    "menu-learned.json",
    "menu-rows.json",
    "menu-warm",
    "bin-usage",
];

/// Copies the roaming files of a pre-split Arke-Q out of upstream Arke's folder into Arke-Q's
/// own (the module docs say why, and what is left behind). Run once at startup, before the log
/// or the settings are read; a no-op after the first run (the [`MIGRATED_MARKER`]), when there
/// is no old folder, or when the old and new folders are the same. In portable mode the old
/// folder is the `data` folder next to the exe and the new one `data-arke-q`.
///
/// Only files Arke-Q does not already have are copied, each through a temporary name so a
/// crash mid-copy leaves no truncated settings behind, and the old folder is only ever read:
/// upstream Arke keeps its files exactly as they were. Failures are logged and otherwise
/// ignored: Arke-Q then starts with what it has, and the marker is still written only when
/// every copy succeeded, so a failed migration is retried on the next start.
pub fn migrate_legacy_roaming() {
    let (old, new) = if let Some(data) = portable_dir() {
        (
            data.with_file_name(LEGACY_PORTABLE_DATA_DIR),
            data.to_path_buf(),
        )
    } else {
        let Some(root) = roaming_root() else { return };
        (root.join(LEGACY_APP_DIR), root.join(APP_DIR))
    };
    migrate_roaming(&old, &new);
}

/// [`migrate_legacy_roaming`] between two folders, for tests.
fn migrate_roaming(old: &Path, new: &Path) {
    if old == new || !old.is_dir() || new.join(MIGRATED_MARKER).is_file() {
        return;
    }
    if let Err(err) = std::fs::create_dir_all(new) {
        log::warn!("migration: cannot create {}: {err}", new.display());
        return;
    }
    let mut copied = 0usize;
    let mut failed = false;
    copy_missing(old, new, true, &mut copied, &mut failed);
    if failed {
        log::warn!(
            "migration: some files could not be copied from {}; will retry next start",
            old.display()
        );
        return;
    }
    if copied > 0 {
        log::info!(
            "migration: copied {copied} file(s) from {} to {} (the old folder is untouched)",
            old.display(),
            new.display()
        );
    }
    if let Err(err) = std::fs::write(new.join(MIGRATED_MARKER), "") {
        log::warn!(
            "migration: cannot write the marker in {}: {err}",
            new.display()
        );
    }
}

/// Copies every file under `old` that `new` does not have yet, recursing into folders.
/// Symlinks are not followed: a link in the old folder is upstream's business, and copying
/// through one could pull in files from outside it.
fn copy_missing(old: &Path, new: &Path, top: bool, copied: &mut usize, failed: &mut bool) {
    let entries = match std::fs::read_dir(old) {
        Ok(entries) => entries,
        Err(err) => {
            log::warn!("migration: cannot read {}: {err}", old.display());
            *failed = true;
            return;
        }
    };
    for entry in entries.flatten() {
        let from = entry.path();
        let name = entry.file_name();
        if top && NOT_MIGRATED.iter().any(|skip| name == *skip) {
            continue;
        }
        let to = new.join(&name);
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {
                if std::fs::create_dir_all(&to).is_ok() {
                    copy_missing(&from, &to, false, copied, failed);
                } else {
                    *failed = true;
                }
            }
            Ok(kind) if kind.is_file() && !to.exists() => {
                // Through a temporary name in the same folder, renamed into place: a crash
                // leaves the temporary, never a half-written settings or workspaces file.
                let tmp = to.with_extension("arke-q-migrating");
                match std::fs::copy(&from, &tmp).and_then(|_| std::fs::rename(&tmp, &to)) {
                    Ok(()) => *copied += 1,
                    Err(err) => {
                        log::warn!("migration: cannot copy {}: {err}", from.display());
                        let _ = std::fs::remove_file(&tmp);
                        *failed = true;
                    }
                }
            }
            _ => {}
        }
    }
}

/// `settings.json` in the roaming folder.
pub fn settings_file() -> Option<PathBuf> {
    roaming_file("settings.json")
}

/// `known_hosts` in the roaming folder: the SFTP host keys the user trusted.
pub fn known_hosts_file() -> Option<PathBuf> {
    roaming_file("known_hosts")
}

/// `arke-q.log` in the local folder.
pub fn log_file() -> Option<PathBuf> {
    local_file("arke-q.log")
}

/// `index.bin` in the cache folder: the search index kept between runs.
pub fn index_cache_file() -> Option<PathBuf> {
    cache_file("index.bin")
}

/// `menu-icons.bin` in the cache folder: the pinned menu commands' pictures.
pub fn menu_icons_file() -> Option<PathBuf> {
    cache_file("menu-icons.bin")
}

/// `menu-learned.json` in the cache folder: what the menu hosts learned of this PC's menus.
pub fn menu_learned_file() -> Option<PathBuf> {
    cache_file("menu-learned.json")
}

/// `menu-rows.json` in the cache folder: what other programs' items in the context menu were last.
pub fn menu_rows_file() -> Option<PathBuf> {
    cache_file("menu-rows.json")
}

/// `menu-warm` in the cache folder: the empty files a menu host warms up with, there only while it
/// does.
pub fn menu_warm_dir() -> Option<PathBuf> {
    cache_file("menu-warm")
}

/// `thumbs` in the cache folder: the thumbnail disk cache.
pub fn thumbs_dir() -> Option<PathBuf> {
    cache_file("thumbs")
}

/// `updates` in the cache folder: downloaded updates.
pub fn updates_dir() -> Option<PathBuf> {
    cache_file("updates")
}

/// `bin-usage` in the local folder: the recycle bin usage records.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "the usage records are Windows' Recycle Bin's")
)]
pub(crate) fn bin_usage_dir() -> Option<PathBuf> {
    local_file("bin-usage")
}

/// `remote` in Arke's temp folder: where remote files are downloaded to. Always has a value (the
/// temp folder falls back to the Windows folder, or to `/tmp`).
pub fn remote_cache_dir() -> PathBuf {
    std::env::temp_dir().join(APP_DIR).join("remote")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files sit under the right root, with the names other code and the uninstaller know.
    /// Nothing is written, and the assertions hold for any value of the variables, so no test
    /// changes the process's environment.
    #[test]
    fn files_sit_under_their_roots() {
        if let Some(dir) = roaming_dir() {
            assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some(APP_DIR));
            assert_eq!(settings_file(), Some(dir.join("settings.json")));
            assert_eq!(known_hosts_file(), Some(dir.join("known_hosts")));
            assert_eq!(roaming_file("shelf.json"), Some(dir.join("shelf.json")));
        } else {
            assert_eq!(settings_file(), None);
        }
        if let Some(dir) = local_dir() {
            assert_eq!(log_file(), Some(dir.join("arke-q.log")));
            assert_eq!(bin_usage_dir(), Some(dir.join("bin-usage")));
        } else {
            assert_eq!(log_file(), None);
        }
        if let Some(dir) = cache_dir() {
            assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some(APP_DIR));
            assert_eq!(index_cache_file(), Some(dir.join("index.bin")));
            assert_eq!(menu_icons_file(), Some(dir.join("menu-icons.bin")));
            assert_eq!(menu_learned_file(), Some(dir.join("menu-learned.json")));
            assert_eq!(menu_rows_file(), Some(dir.join("menu-rows.json")));
            assert_eq!(menu_warm_dir(), Some(dir.join("menu-warm")));
            assert_eq!(thumbs_dir(), Some(dir.join("thumbs")));
            assert_eq!(updates_dir(), Some(dir.join("updates")));
        } else {
            assert_eq!(index_cache_file(), None);
        }
        // Windows keeps the cache with the local files.
        if cfg!(windows) {
            assert_eq!(cache_dir(), local_dir());
        }
    }

    /// Portable mode is a `data-arke-q` folder or a marker file next to the exe; nothing is created.
    #[test]
    fn portable_is_a_data_folder_or_a_marker_next_to_the_exe() {
        let exe_dir = tempfile::tempdir().unwrap();
        let dir = exe_dir.path();
        assert_eq!(detect_portable(dir), None, "a plain folder");
        // A marker file turns it on without the folder, which is not made here.
        std::fs::write(dir.join("portable"), "").unwrap();
        assert_eq!(detect_portable(dir), Some(dir.join(PORTABLE_DATA_DIR)));
        assert!(!dir.join(PORTABLE_DATA_DIR).exists());
        std::fs::remove_file(dir.join("portable")).unwrap();
        std::fs::write(dir.join("portable.txt"), "").unwrap();
        assert_eq!(detect_portable(dir), Some(dir.join(PORTABLE_DATA_DIR)));
        std::fs::remove_file(dir.join("portable.txt")).unwrap();
        // So does Arke-Q's folder, and the pre-split `data` folder (migrated out of, never
        // written); a file named like either does not.
        std::fs::create_dir(dir.join(PORTABLE_DATA_DIR)).unwrap();
        assert_eq!(detect_portable(dir), Some(dir.join(PORTABLE_DATA_DIR)));
        std::fs::remove_dir(dir.join(PORTABLE_DATA_DIR)).unwrap();
        std::fs::create_dir(dir.join("data")).unwrap();
        assert_eq!(detect_portable(dir), Some(dir.join(PORTABLE_DATA_DIR)));
        // A folder named like the marker is not the marker file.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join("portable")).unwrap();
        assert_eq!(detect_portable(other.path()), None);
    }

    /// Both roots become the one `data` folder, whatever the variables say.
    #[test]
    fn portable_replaces_both_roots() {
        let data = Path::new(r"D:\tool\data");
        assert_eq!(roaming_dir_in(Some(data)), Some(data.to_path_buf()));
        assert_eq!(local_dir_in(Some(data)), Some(data.to_path_buf()));
        assert_eq!(
            roaming_dir_in(None),
            roaming_root().map(|r| r.join(APP_DIR))
        );
        assert_eq!(local_dir_in(None), local_root().map(|r| r.join(APP_DIR)));
    }

    /// Migration copies what Arke-Q lacks, overwrites nothing, leaves the old folder alone,
    /// skips the folder handler backup, and runs only once.
    #[test]
    fn migration_copies_missing_roaming_files_once() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join(LEGACY_APP_DIR);
        let new = root.path().join(APP_DIR);
        std::fs::create_dir_all(old.join("sub")).unwrap();
        std::fs::write(old.join("settings.json"), "old settings").unwrap();
        std::fs::write(old.join("workspaces.json"), "presets").unwrap();
        std::fs::write(old.join("folder-handler-backup.json"), "upstream backup").unwrap();
        // Local/cache files sharing the folder (portable mode) are rebuilt, not copied.
        std::fs::create_dir_all(old.join("updates")).unwrap();
        std::fs::write(old.join("updates").join("Arke-0.1.0.exe"), "upstream").unwrap();
        std::fs::write(old.join("arke.log"), "old log").unwrap();
        std::fs::write(old.join("sub").join("nested.json"), "nested").unwrap();
        // Arke-Q already has settings of its own: they win.
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("settings.json"), "arke-q settings").unwrap();

        migrate_roaming(&old, &new);
        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
        assert_eq!(read(new.join("settings.json")), "arke-q settings");
        assert_eq!(read(new.join("workspaces.json")), "presets");
        assert_eq!(read(new.join("sub").join("nested.json")), "nested");
        assert!(!new.join("folder-handler-backup.json").exists());
        assert!(!new.join("updates").exists());
        assert!(!new.join("arke.log").exists());
        assert_eq!(
            read(old.join("workspaces.json")),
            "presets",
            "old folder untouched"
        );
        assert!(new.join(MIGRATED_MARKER).is_file());

        // Once only: a preset deleted in Arke-Q stays deleted.
        std::fs::remove_file(new.join("workspaces.json")).unwrap();
        migrate_roaming(&old, &new);
        assert!(!new.join("workspaces.json").exists());
    }

    /// No old folder, no migration and no marker: a later old folder is still picked up.
    #[test]
    fn migration_without_an_old_folder_does_nothing() {
        let root = tempfile::tempdir().unwrap();
        let new = root.path().join(APP_DIR);
        migrate_roaming(&root.path().join(LEGACY_APP_DIR), &new);
        assert!(!new.exists());
    }

    #[test]
    fn remote_downloads_go_to_the_temp_folder() {
        assert!(remote_cache_dir().ends_with(Path::new(APP_DIR).join("remote")));
    }

    /// An XDG variable wins when it is an absolute path; otherwise the folder is in the home
    /// folder, and without one there is none.
    #[cfg(not(windows))]
    #[test]
    fn xdg_roots_fall_back_to_the_home_folder() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        assert_eq!(
            xdg_root_of(os("/srv/conf"), os("/home/me"), ".config"),
            Some(PathBuf::from("/srv/conf"))
        );
        assert_eq!(
            xdg_root_of(None, os("/home/me"), ".config"),
            Some(PathBuf::from("/home/me/.config"))
        );
        assert_eq!(
            xdg_root_of(os("conf"), os("/home/me"), ".local/state"),
            Some(PathBuf::from("/home/me/.local/state")),
            "a relative value is ignored"
        );
        assert_eq!(xdg_root_of(None, os(""), ".cache"), None);
        assert_eq!(xdg_root_of(None, None, ".cache"), None);
    }
}
