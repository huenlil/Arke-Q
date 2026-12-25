//! Dual pane extras and saved workspaces, the parts of `Workspace` that look at more than one
//! pane or tab at a time:
//!
//! - **Synchronized browsing** (Ctrl+Shift+S): going into a subfolder or up in the active pane
//!   repeats the same relative move in the other pane, when that folder exists there.
//! - **Compare folders** (Ctrl+Shift+D): marks items that only one side has or that differ in size
//!   or modified time (`arke_core::compare`, run off the UI thread). Stops when either pane goes
//!   to another folder; refreshes when a listing changes.
//! - **Saved workspaces**: the open tabs, with their splits, folders and the folders expanded in
//!   their lists, saved under a name (`saved_workspaces.rs`). Opening one replaces the open tabs;
//!   pinned tabs stay. One is changed only when asked ("Update with current tabs", #445).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arke_core::NavKind;
use arke_core::path::{PathMove, apply_move, path_move};
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, Focusable, SharedString, Subscription, Task,
    Window, div, prelude::*, svg,
};
use rust_i18n::t;

use super::{Tab, Workspace};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::explorer::Explorer;
use crate::saved_workspaces::{SavedWorkspace, WorkspaceStore, clean_name};
use crate::settings::SessionTab;
use crate::text_input::{InputEvent, TextInput};
use crate::theme;
use crate::workspace::TooltipBelowExt as _;

/// This window's saved workspaces: the Workspaces panel while it is open, and the saved workspace
/// its tabs came from. Only this module changes it; the session code reads what the window shows
/// with [`Saved::shown`] and puts it back with [`Saved::restore_shown`].
pub(super) struct Saved {
    /// The Workspaces panel, while it is open.
    panel: Option<(Entity<WorkspacesPanel>, Subscription)>,
    /// The panel closed without a choice, fading out (it draws itself leaving).
    closing: Option<crate::motion::Leaving<Entity<WorkspacesPanel>>>,
    /// The saved workspace this window was opened from or saved as last (#269).
    shown: Option<ShownWorkspace>,
}

impl Saved {
    /// No panel open and no saved workspace shown. The window follows the saved workspaces itself
    /// (`redraw::Stores::WORKSPACES`).
    pub(super) const fn new() -> Self {
        Self {
            panel: None,
            closing: None,
            shown: None,
        }
    }

    /// The saved workspace this window shows, if any.
    pub(super) const fn shown(&self) -> Option<&ShownWorkspace> {
        self.shown.as_ref()
    }

    /// The window shows `shown` again, as the last session left it.
    pub(super) fn restore_shown(&mut self, shown: ShownWorkspace) {
        self.shown = Some(shown);
    }

    /// The Workspaces panel to draw: the open one, or one closed without a choice fading out.
    pub(super) fn panel(&self) -> Option<Entity<WorkspacesPanel>> {
        self.panel.as_ref().map_or_else(
            || self.closing.as_ref().map(|ghost| ghost.value.clone()),
            |(panel, _)| Some(panel.clone()),
        )
    }
}

/// A running folder comparison in a split tab.
pub(super) struct CompareState {
    /// Listing (generation, version) of each pane the current marks belong to; when either
    /// changes (a refresh, a file copied over) the comparison runs again.
    seen: Option<[(u64, u64); 2]>,
    _task: Option<Task<()>>,
}

impl Workspace {
    // --- Synchronized browsing ---

    /// Turns synchronized browsing on or off. Not in a pinned tab: its panes keep their folders,
    /// so there would be nothing to repeat.
    pub(super) fn toggle_sync(&mut self, tab_ix: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self
            .tabs
            .get_mut(tab_ix)
            .filter(|t| t.is_split() && !t.pinned)
        {
            tab.synced = !tab.synced;
            // Start from where both panes are now.
            for pane in &mut tab.panes {
                pane.last = pane.view.read(cx).current_path().map(Path::to_path_buf);
            }
            cx.notify();
        }
    }

    /// A pane finished opening `path`. Ends a comparison, and with synchronized browsing repeats
    /// the move in the other pane (only for moves the user made in the active pane, so the
    /// repeated move doesn't bounce back).
    pub(super) fn pane_navigated(
        &mut self,
        tab_ix: usize,
        pane_ix: usize,
        path: &Path,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get_mut(tab_ix) else {
            return;
        };
        let Some(pane) = tab.panes.get_mut(pane_ix) else {
            return;
        };
        // The mark of "Open folders in Arke" (#285) holds only while this side stays on its folder.
        if pane
            .early
            .as_ref()
            .is_some_and(|(early, _)| !crate::explorer::same_folder(early, path))
        {
            pane.early = None;
        }
        let old = pane.last.replace(path.to_path_buf());
        if old.as_deref() == Some(path) {
            // A refresh: the comparison picks the new listing up by itself.
            return;
        }
        if tab.compare.take().is_some() {
            for pane in &tab.panes {
                pane.view.update(cx, |e, cx| e.set_compare(None, cx));
            }
            cx.notify();
        }
        if !tab.synced || tab.pinned || !tab.is_split() || pane_ix != tab.active_pane {
            return;
        }
        let Some(step) = old.and_then(|old| path_move(&old, path)) else {
            return;
        };
        let other = tab.panes[1 - pane_ix.min(1)].view.clone();
        let Some(base) = other.read(cx).current_path().map(Path::to_path_buf) else {
            return;
        };
        // A parent always exists; a subfolder of the same name may not, which is looked up off
        // the UI thread (it may be a slow network folder).
        let fs = Arc::clone(&self.services.fs);
        let (tx, rx) = flume::bounded(1);
        let from = base.clone();
        crate::explorer::spawn_thread("sync-browse", move || {
            let target = match &step {
                PathMove::Down(names) => find_subfolder(fs.as_ref(), &from, names),
                PathMove::Up(_) => apply_move(&from, &step),
            };
            let _ = tx.send(target);
        });
        cx.spawn(async move |_, cx| {
            let Ok(Some(target)) = rx.recv_async().await else {
                return;
            };
            other.update(cx, |e, cx| {
                // Skip it if that pane went somewhere else in the meantime.
                if e.current_path() == Some(base.as_path()) {
                    e.navigate(target, NavKind::New, cx);
                }
            });
        })
        .detach();
    }

    // --- Compare folders ---

    pub(super) fn toggle_compare(&mut self, tab_ix: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(tab_ix).filter(|t| t.is_split()) else {
            return;
        };
        tab.compare = match tab.compare.take() {
            Some(_) => None,
            None => Some(CompareState {
                seen: None,
                _task: None,
            }),
        };
        for pane in &tab.panes {
            pane.view.update(cx, |e, cx| e.set_compare(None, cx));
        }
        cx.notify();
    }

    pub(super) fn select_differences(&mut self, tab_ix: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(tab_ix).filter(|t| t.compare.is_some()) else {
            return;
        };
        for pane in &tab.panes {
            pane.view.update(cx, Explorer::select_compared);
        }
    }

    /// Before paint: (re)runs the active tab's comparison once both listings are complete and
    /// whenever either changes. The work happens on a background thread.
    pub(super) fn refresh_compare(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.compare.is_none() || !tab.is_split() {
            return;
        }
        let listing = |ix: usize| {
            tab.panes[ix]
                .view
                .read(cx)
                .model
                .as_ref()
                .filter(|m| m.complete)
                .map(|m| ((m.generation, m.version), Arc::clone(&m.entries)))
        };
        let (Some((left_key, left)), Some((right_key, right))) = (listing(0), listing(1)) else {
            return;
        };
        let key = [left_key, right_key];
        let id = tab.id;
        let views = [tab.panes[0].view.clone(), tab.panes[1].view.clone()];
        if tab.compare.as_ref().is_some_and(|c| c.seen == Some(key)) {
            return;
        }
        let work = cx
            .background_executor()
            .spawn(async move { arke_core::compare::compare(&left, &right) });
        let task = cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                // Still comparing the same listings?
                let current = this
                    .tabs
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.compare.as_ref())
                    .is_some_and(|c| c.seen == Some(key));
                if !current {
                    return;
                }
                let [left, right] = views;
                left.update(cx, |e, cx| e.set_compare(Some(Arc::new(result.left)), cx));
                right.update(cx, |e, cx| e.set_compare(Some(Arc::new(result.right)), cx));
            });
        });
        self.tabs[self.active].compare = Some(CompareState {
            seen: Some(key),
            _task: Some(task),
        });
    }

    // --- Saved workspaces ---

    /// Opens the Workspaces panel: save the open tabs (under a name made from them), open, update,
    /// rename or delete saved ones.
    pub(crate) fn open_workspaces(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saved.panel.is_some() {
            return;
        }
        let snapshot = self.workspace_snapshot(cx);
        let base = self.name_from_tabs(snapshot.tabs.len(), cx);
        let panel = cx.new(|cx| WorkspacesPanel::new(snapshot, &base, window, cx));
        let events = cx.subscribe_in(&panel, window, |this, panel, event, window, cx| {
            if let PanelEvent::Renamed { from, to } = event {
                // The panel stays open; the name shown beside the tabs follows.
                if let Some(shown) = this.saved.shown.as_mut()
                    && shown.name.to_lowercase() == from.to_lowercase()
                {
                    shown.name.clone_from(to);
                }
                cx.notify();
                return;
            }
            this.saved.panel = None;
            match event {
                PanelEvent::Open(name) => this.open_saved_workspace(name, window, cx),
                PanelEvent::Saved(name) => {
                    this.saved.shown = Some(ShownWorkspace {
                        name: name.clone(),
                        tabs: this.tabs.iter().map(|t| t.id).collect(),
                    });
                }
                PanelEvent::Updated(before) => {
                    this.saved.shown = Some(ShownWorkspace {
                        name: before.name.clone(),
                        tabs: this.tabs.iter().map(|t| t.id).collect(),
                    });
                    this.offer_update_undo(before.clone(), cx);
                }
                PanelEvent::Deleted { ix, saved } => {
                    this.offer_workspace_undo(*ix, saved.clone(), cx);
                }
                PanelEvent::ImportQdr => this.import_qdr_preset(window, cx),
                PanelEvent::ExportQdrCurrent => this.export_qdr_current(cx),
                PanelEvent::ExportQdrSaved(name) => this.export_qdr_saved(name, cx),
                PanelEvent::Closed => {
                    crate::motion::Leaving::start(
                        this,
                        panel.clone(),
                        |this| &mut this.saved.closing,
                        cx,
                    );
                }
                PanelEvent::Renamed { .. } => {}
            }
            this.focus_active(window, cx);
            cx.notify();
        });
        self.saved.panel = Some((panel, events));
        cx.notify();
    }

    /// A saved workspace was deleted in the panel, which closed so the toast is in reach: the
    /// toast says so and offers Undo for a while, as for a favorite taken off the sidebar. Undo
    /// puts it back in its place.
    fn offer_workspace_undo(&self, ix: usize, saved: SavedWorkspace, cx: &mut Context<Self>) {
        let text = t!("workspaces.deleted", name = saved.name.as_str()).into_owned();
        self.active_view().update(cx, |view, cx| {
            view.notice.text = Some(text.clone());
            view.notice.actions = vec![crate::explorer::NoticeAction {
                text,
                label: t!("toast.undo").into_owned().into(),
                run: std::rc::Rc::new(move |cx: &mut App| {
                    WorkspaceStore::global(cx).update(cx, |store, cx| {
                        store.update(|w| w.restore(ix, saved.clone()), cx);
                    });
                }),
            }];
            cx.notify();
        });
    }

    /// A saved workspace was updated with the open tabs in the panel, which closed (#445): the
    /// toast says so and offers Undo for a while, which puts back the tabs it had (`before`).
    fn offer_update_undo(&self, before: SavedWorkspace, cx: &mut Context<Self>) {
        let text = t!("workspaces.updated", name = before.name.as_str()).into_owned();
        self.active_view().update(cx, |view, cx| {
            view.notice.text = Some(text.clone());
            view.notice.actions = vec![crate::explorer::NoticeAction {
                text,
                label: t!("toast.undo").into_owned().into(),
                run: std::rc::Rc::new(move |cx: &mut App| {
                    WorkspaceStore::global(cx).update(cx, |store, cx| {
                        store.update(|w| w.put_back(before.clone()), cx);
                    });
                }),
            }];
            cx.notify();
        });
    }

    /// The name a new workspace is offered under (#829): the title of the first tab that isn't
    /// pinned (pinned tabs stay in every workspace, so they don't tell one apart), and how many
    /// tabs come with it, as in "Downloads + 2". `count` is the number of tabs saved. "Workspace"
    /// when no tab has a title.
    fn name_from_tabs(&self, count: usize, cx: &App) -> String {
        let tab = self
            .tabs
            .iter()
            .find(|t| !t.pinned)
            .or_else(|| self.tabs.first());
        let title = tab.map(|tab| {
            let view = tab.view();
            tab.name
                .clone()
                .filter(|_| tab.pinned)
                .or_else(|| self.page_title(view.entity_id()).map(|(title, _)| title))
                .unwrap_or_else(|| view.read(cx).folder_title().to_string())
        });
        match title.as_deref().map(clean_name).filter(|t| !t.is_empty()) {
            Some(title) if count > 1 => t!(
                "workspaces.name_more",
                name = title,
                count = arke_core::format::format_count(count - 1)
            )
            .into_owned(),
            Some(title) => title,
            None => t!("workspaces.default_name").into_owned(),
        }
    }

    /// Opens the saved workspace `name`: its tabs replace the open ones, except pinned tabs,
    /// which stay (a pinned tab the workspace also has isn't opened twice). One Ctrl+Shift+T
    /// brings the replaced tabs back.
    pub(crate) fn open_saved_workspace(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved: Option<SavedWorkspace> = WorkspaceStore::global(cx)
            .read(cx)
            .workspaces()
            .get(name)
            .cloned();
        let Some(saved) = saved.filter(|w| !w.tabs.is_empty()) else {
            return;
        };
        // The preset's layout comes with its tabs (old presets: classic).
        self.layout = saved.layout_preset();
        self.quad_col_ratio = saved.quad_col_ratio;
        self.quad_row_ratio = saved.quad_row_ratio;
        self.quad_active_quadrant = saved.quad_active_quadrant.min(3);
        self.set_pane_names(&saved.pane_names);
        self.set_pane_colors(&saved.pane_colors);
        let replaced: Vec<u64> = self
            .tabs
            .iter()
            .filter(|t| !t.pinned)
            .map(|t| t.id)
            .collect();
        let pinned: Vec<(u64, Vec<PathBuf>)> = self
            .tabs
            .iter()
            .filter(|t| t.pinned)
            .map(|t| (t.id, tab_paths(t, cx)))
            .collect();
        let mut active = None;
        let mut first = None;
        let mut opened = Vec::with_capacity(saved.tabs.len());
        for (ix, tab) in saved.tabs.iter().enumerate() {
            // The same folders in another spelling (`C:\Work` and `c:\work\`) are the same tab.
            let already = tab
                .pinned
                .then(|| {
                    pinned.iter().find(|(_, p)| {
                        p.len() == tab.panes.len()
                            && p.iter()
                                .zip(&tab.panes)
                                .all(|(a, b)| crate::explorer::same_folder(a, b))
                    })
                })
                .flatten();
            let id = match already {
                Some((id, _)) => {
                    // A pinned tab already open takes the preset's quadrant for it.
                    if let Some(open) = self.tabs.iter_mut().find(|t| t.id == *id) {
                        open.quadrant = tab.quadrant.min(3);
                        open.color = tab.color;
                        if tab.quad_active {
                            self.quad_active_tabs[open.quadrant] = Some(*id);
                        }
                    }
                    if let Some(open_ix) = self.tabs.iter().position(|t| t.id == *id) {
                        self.apply_saved_preview(open_ix, tab, cx);
                    }
                    *id
                }
                None => match self.open_saved_tab(tab, window, cx) {
                    Some(id) => id,
                    None => continue,
                },
            };
            first.get_or_insert(id);
            opened.push(id);
            if ix == saved.active {
                active = Some(id);
            }
        }
        self.close_replaced(&replaced, cx);
        self.keep_pins_first();
        self.ensure_quadrants(window, cx);
        self.saved.shown = (!opened.is_empty()).then(|| ShownWorkspace {
            name: saved.name.clone(),
            tabs: opened,
        });
        let active = active.or(first);
        self.active = self
            .tabs
            .iter()
            .position(|t| Some(t.id) == active)
            .unwrap_or(0);
        self.note_active_tab();
        self.focus_active(window, cx);
        cx.notify();
    }

    /// The known folders as this window's places know them (redirected ones included),
    /// over the environment's guesses: what `shell:` paths in a `.qdr` file mean here.
    fn shell_folders(&self, cx: &App) -> crate::qdr::ShellFolders {
        use crate::shell::{KnownFolder, PlaceKind};
        let mut folders = crate::qdr::ShellFolders::from_env();
        for place in self.active_view().read(cx).places.iter() {
            let slot = match place.kind {
                PlaceKind::Folder(KnownFolder::Profile) => &mut folders.profile,
                PlaceKind::Folder(KnownFolder::Desktop) => &mut folders.desktop,
                PlaceKind::Folder(KnownFolder::Downloads) => &mut folders.downloads,
                PlaceKind::Folder(KnownFolder::Documents) => &mut folders.documents,
                PlaceKind::Folder(KnownFolder::Pictures) => &mut folders.pictures,
                PlaceKind::Folder(KnownFolder::Music) => &mut folders.music,
                PlaceKind::Folder(KnownFolder::Videos) => &mut folders.videos,
                _ => continue,
            };
            *slot = Some(place.path.clone());
        }
        folders
    }

    /// A line on the active pane's notice bar (import/export results).
    fn qdr_notice(&self, text: String, cx: &mut Context<Self>) {
        self.active_view().update(cx, |view, cx| {
            view.notice.text = Some(text);
            view.notice.actions = Vec::new();
            cx.notify();
        });
    }

    /// Imports a Q-Dir preset file (`.qdr`): the Windows "Open" dialog picks it, it becomes
    /// a saved workspace named after the file (made free of taken names) and opens at once.
    pub(crate) fn import_qdr_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folders = self.shell_folders(cx);
        let request = crate::shell::PickRequest {
            title: t!("workspaces.qdr_pick_title").into_owned(),
            filter_name: t!("workspaces.qdr_filter").into_owned(),
            patterns: "*.qdr".to_owned(),
            folder: folders.downloads.clone(),
        };
        let shell = Arc::clone(&self.services.shell);
        let owner = Explorer::owner_from(window);
        let (tx, rx) = flume::bounded(1);
        crate::explorer::spawn_thread("qdr-import", move || {
            let picked = shell.pick_file(&request, owner);
            let result = match picked {
                Ok(Some(path)) => {
                    let stem = path
                        .file_stem()
                        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                    std::fs::read(&path)
                        .map_err(|err| err.to_string())
                        .and_then(|bytes| {
                            crate::qdr::parse(&bytes, &folders).map_err(|err| err.to_string())
                        })
                        .map(|preset| (stem, preset))
                }
                Ok(None) => Err(String::new()),
                Err(err) => Err(err.to_string()),
            };
            let _ = tx.send(result);
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.recv_async().await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok((stem, preset)) => {
                    let skipped = preset.skipped;
                    let name = WorkspaceStore::global(cx).update(cx, |store, cx| {
                        let base = clean_name(&stem);
                        let base = if base.is_empty() {
                            t!("workspaces.default_name").into_owned()
                        } else {
                            base
                        };
                        let name = store.workspaces().free_name(&base);
                        store
                            .update(
                                |w| {
                                    w.save_layout(
                                        &name,
                                        preset.tabs,
                                        preset.active,
                                        Some(preset.layout),
                                        preset.col_ratio,
                                        preset.row_ratio,
                                        preset.active_quadrant,
                                        preset.pane_names,
                                        preset.pane_colors,
                                    )
                                },
                                cx,
                            )
                            .ok()
                            .map(|_| name)
                    });
                    if let Some(name) = name {
                        this.open_saved_workspace(&name, window, cx);
                        let mut text =
                            t!("workspaces.qdr_imported", name = name.as_str()).into_owned();
                        if skipped > 0 {
                            text.push(' ');
                            text.push_str(&t!("workspaces.qdr_skipped", count = skipped));
                        }
                        this.qdr_notice(text, cx);
                    } else {
                        let text = t!(
                            "workspaces.qdr_failed",
                            error = t!("workspaces.name_empty").into_owned()
                        )
                        .into_owned();
                        this.qdr_notice(text, cx);
                    }
                }
                // An empty error is the dialog cancelled: nothing to say.
                Err(error) if !error.is_empty() => {
                    let text = t!("workspaces.qdr_failed", error = error).into_owned();
                    this.qdr_notice(text, cx);
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    /// Exports the open tabs as a `.qdr` file in Downloads, named after the shown workspace.
    pub(crate) fn export_qdr_current(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.workspace_snapshot(cx);
        let name = self
            .shown_workspace_name(cx)
            .unwrap_or_else(|| t!("workspaces.default_name").into_owned());
        self.export_qdr(
            &name,
            snapshot
                .pane_layout
                .unwrap_or(crate::settings::LayoutPreset::ClassicSingle),
            &snapshot.tabs,
            snapshot.active,
            snapshot.quad_col_ratio,
            snapshot.quad_row_ratio,
            snapshot.quad_active_quadrant,
            &snapshot.pane_names,
            &snapshot.pane_colors,
            cx,
        );
    }

    /// Exports the saved workspace `name` as a `.qdr` file in Downloads.
    pub(crate) fn export_qdr_saved(&mut self, name: &str, cx: &mut Context<Self>) {
        let saved = WorkspaceStore::global(cx)
            .read(cx)
            .workspaces()
            .get(name)
            .cloned();
        if let Some(saved) = saved {
            self.export_qdr(
                &saved.name.clone(),
                saved.layout_preset(),
                &saved.tabs,
                saved.active,
                saved.quad_col_ratio,
                saved.quad_row_ratio,
                saved.quad_active_quadrant,
                &saved.pane_names,
                &saved.pane_colors,
                cx,
            );
        }
    }

    /// Writes one preset as `<name>.qdr` in Downloads (a free name there), as settings
    /// export does; Arke has no save dialog. The notice says where it landed.
    #[expect(
        clippy::too_many_arguments,
        reason = "one preset, as save_layout takes it"
    )]
    fn export_qdr(
        &mut self,
        name: &str,
        layout: crate::settings::LayoutPreset,
        tabs: &[SessionTab],
        active: usize,
        col_ratio: f32,
        row_ratio: f32,
        active_quadrant: usize,
        pane_names: &[Option<String>],
        pane_colors: &[Option<String>],
        cx: &mut Context<Self>,
    ) {
        let folders = self.shell_folders(cx);
        let Some(folder) = folders
            .downloads
            .clone()
            .or_else(|| folders.profile.clone())
        else {
            let text = t!("backup.no_folder").into_owned();
            self.qdr_notice(text, cx);
            return;
        };
        let text = crate::qdr::render(
            layout,
            tabs,
            active,
            col_ratio,
            row_ratio,
            active_quadrant,
            pane_names,
            pane_colors,
            &folders,
        );
        let stem: String = name
            .chars()
            .map(|c| {
                if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let stem = stem.trim().trim_end_matches('.').to_owned();
        let stem = if stem.is_empty() {
            t!("workspaces.default_name").into_owned()
        } else {
            stem
        };
        // Real Q-Dir writes .qdr as UTF-16LE with CRLF; match it.
        let mut bytes = vec![0xff, 0xfe];
        for unit in text.replace('\n', "\r\n").encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let (tx, rx) = flume::bounded::<Result<PathBuf, String>>(1);
        crate::explorer::spawn_thread("qdr-export", move || {
            let file = arke_core::path::unique_file_name(&stem, "qdr", |n| folder.join(n).exists());
            let path = folder.join(file);
            let result = std::fs::write(&path, bytes)
                .map(|()| path.clone())
                .map_err(|err| err.to_string());
            let _ = tx.send(result);
        });
        cx.spawn(async move |this, cx| {
            let Ok(result) = rx.recv_async().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let text = match result {
                    Ok(path) => t!("workspaces.qdr_exported", path = path.display().to_string())
                        .into_owned(),
                    Err(error) => t!("workspaces.qdr_failed", error = error).into_owned(),
                };
                this.qdr_notice(text, cx);
            });
        })
        .detach();
    }

    /// Opens one saved tab at the end of its quadrant; returns its id.
    fn open_saved_tab(
        &mut self,
        saved: &SessionTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let first = saved.panes.first()?.clone();
        let quadrant = saved.quadrant.min(3);
        let at = if self.is_quad() {
            self.quadrant_span(quadrant).1
        } else {
            self.tabs.len()
        };
        let ix = self.insert_tab_in_quadrant(first, quadrant, at, false, window, cx);
        if let Some(second) = saved.panes.get(1) {
            if self.is_quad() {
                // Quad tabs have one pane: the other side is a tab in the same quadrant.
                let second_ix = self.insert_tab_in_quadrant(
                    second.clone(),
                    quadrant,
                    ix + 1,
                    false,
                    window,
                    cx,
                );
                if let Some(&on) = saved.preview.get(1)
                    && let Some(tab) = self.tabs.get(second_ix)
                {
                    tab.view()
                        .clone()
                        .update(cx, |e, cx| e.set_preview_pane(on, cx));
                }
            } else {
                self.split(ix, second.clone(), window, cx);
            }
        }
        let tab = self.tabs.get_mut(ix)?;
        if tab.is_split() {
            tab.active_pane = saved.active_pane.min(1);
            tab.ratio = saved.ratio.clamp(0.2, 0.8);
            tab.synced = saved.synced;
        }
        tab.pinned = saved.pinned;
        tab.name = saved.name.clone().filter(|_| saved.pinned);
        tab.quadrant = quadrant;
        tab.color = saved.color;
        if saved.quad_active {
            self.quad_active_tabs[quadrant] = Some(tab.id);
        }
        // The folders that were expanded in each side's list open again once it is listed (#760).
        for (pane, (path, names)) in tab
            .panes
            .iter()
            .zip(saved.panes.iter().zip(&saved.expanded))
        {
            if !names.is_empty() {
                pane.view
                    .update(cx, |e, _| e.restore_expanded(path.clone(), names));
            }
        }
        let id = tab.id;
        self.apply_saved_preview(ix, saved, cx);
        Some(id)
    }
}

/// `base` followed by `names`, each matched case-insensitively against the folders actually
/// there (so the path keeps the other side's own spelling). `None` if one is missing.
fn find_subfolder(
    fs: &dyn arke_core::Fs,
    base: &Path,
    names: &[std::ffi::OsString],
) -> Option<PathBuf> {
    let mut dir = base.to_path_buf();
    for name in names {
        let want = name.to_string_lossy().to_lowercase();
        let found = fs
            .read_dir(&dir)
            .ok()?
            .filter_map(Result::ok)
            .find(|e| e.is_dir_like() && *e.sort_key == *want.as_str())?;
        dir.push(&*found.name);
    }
    Some(dir)
}

/// Folder of each pane of a tab.
fn tab_paths(tab: &Tab, cx: &App) -> Vec<PathBuf> {
    tab.panes
        .iter()
        .filter_map(|p| p.view.read(cx).display_path().map(Path::to_path_buf))
        .collect()
}

/// The saved workspace a window shows (#269): opened from it, or saved as it last.
pub(super) struct ShownWorkspace {
    name: String,
    /// The tabs that came from it (or were saved in it): once they are all closed, the window
    /// no longer shows it.
    tabs: Vec<u64>,
}

impl ShownWorkspace {
    /// The workspace `name` shown by the tabs `tabs` (ids), as the last session left it.
    pub(super) const fn new(name: String, tabs: Vec<u64>) -> Self {
        Self { name, tabs }
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Whether the tab `id` came from the workspace.
    pub(super) fn has(&self, id: u64) -> bool {
        self.tabs.contains(&id)
    }
}

impl Workspace {
    /// The name of the saved workspace this window shows, while one of its tabs is open and it
    /// is still saved.
    pub(super) fn shown_workspace_name(&self, cx: &mut App) -> Option<String> {
        let shown = self.saved.shown.as_ref()?;
        if !self.tabs.iter().any(|t| shown.tabs.contains(&t.id)) {
            return None;
        }
        let store = WorkspaceStore::global(cx);
        store
            .read(cx)
            .workspaces()
            .get(&shown.name)
            .map(|w| w.name.clone())
    }

    /// The workspace's name, small and muted, after the Tabs heading or before the Workspaces
    /// button of the tab strip.
    pub(super) fn workspace_label(&self, cx: &mut App) -> Option<gpui::Div> {
        workspace_label_of(self.shown_workspace_name(cx))
    }

    /// The tab list's name for screen readers: "Tabs", then the workspace's name.
    pub(super) fn tabs_label(&self, cx: &mut App) -> String {
        tabs_label_of(self.shown_workspace_name(cx))
    }

    /// The always-visible Presets entry (sidebar Tabs heading, title bar, tab strip):
    /// icon and label, opening the Workspaces/Presets panel of window `ws`.
    pub(super) fn workspaces_button(ws: gpui::WeakEntity<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id("open-workspaces")
            .debug_selector(|| "open-workspaces".to_owned())
            .a11y(gpui::Role::Button, t!("workspaces.presets").into_owned())
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_4())
            .h(theme::h_ctl_xs())
            .px(theme::s_8())
            .rounded(theme::r_8())
            .cursor_pointer()
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .hover(|s| s.bg(theme::wash_strong()).text_color(theme::text()))
            .child(
                svg()
                    .path(Icon::Workspaces.path())
                    .size(theme::icon())
                    .flex_none()
                    .text_color(theme::text_subtle()),
            )
            .child(t!("workspaces.presets"))
            .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = ws.update(cx, |this, cx| this.open_workspaces(window, cx));
            })
            .tooltip_below(t!("workspaces.title").into_owned())
    }
}

/// The name of the saved workspace a window shows (`name`), small and muted, after the Tabs
/// heading or before the Workspaces button of the tab strip.
pub(super) fn workspace_label_of(name: Option<String>) -> Option<gpui::Div> {
    let name = name?;
    Some(
        div()
            .debug_selector(|| "tabs-workspace".to_owned())
            .min_w_0()
            .truncate()
            .text_size(theme::fs_12())
            .text_color(theme::text_subtle())
            .child(name),
    )
}

/// The tab list's name for screen readers: "Tabs", then the name of the saved workspace shown.
pub(super) fn tabs_label_of(name: Option<String>) -> String {
    let tabs = t!("sidebar.tabs");
    match name {
        Some(name) => crate::a11y::item_label(&tabs, &[name]),
        None => tabs.into_owned(),
    }
}

/// What the panel asks the window to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PanelEvent {
    Open(String),
    /// The open tabs were saved under this name (the panel closes).
    Saved(String),
    /// A saved workspace now holds the open tabs instead of these (the panel closes): the window
    /// offers to undo it (#445).
    Updated(SavedWorkspace),
    /// A saved workspace was renamed (the panel stays open).
    Renamed {
        from: String,
        to: String,
    },
    /// The workspace that was at `ix` in the list was deleted (the panel closes): the window
    /// offers to undo it.
    Deleted {
        ix: usize,
        saved: SavedWorkspace,
    },
    /// Import a Q-Dir preset file (.qdr) as a saved workspace and open it.
    ImportQdr,
    /// Export the open tabs as a Q-Dir preset file (.qdr).
    ExportQdrCurrent,
    /// Export this saved workspace as a Q-Dir preset file (.qdr).
    ExportQdrSaved(String),
    Closed,
}

/// The Workspaces panel: a name field to save the open tabs, then the saved workspaces, each
/// opened with a click and updated with the open tabs, renamed or deleted from its row. It saves
/// and edits the list itself; only opening one, and Undo after updating or deleting one, go back
/// to the window.
pub(crate) struct WorkspacesPanel {
    /// The open tabs and layout when the panel opened (it is modal, so they can't change
    /// meanwhile): a folder preset saves the layout with the tabs.
    snapshot: crate::settings::Session,
    name: Entity<TextInput>,
    /// The dialog's own focus, which keeps Tab inside it (#795).
    focus: gpui::FocusHandle,
    error: Option<SharedString>,
    /// Row being renamed: its current name and the input.
    renaming: Option<(String, Entity<TextInput>, Subscription)>,
    rename_error: Option<SharedString>,
    /// Closed without a choice, and fading out until the window drops it.
    leaving: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PanelEvent> for WorkspacesPanel {}

impl WorkspacesPanel {
    /// `base`: the name offered for the open tabs, made free of the saved ones' names.
    fn new(
        snapshot: crate::settings::Session,
        base: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name =
            cx.new(|cx| TextInput::new(t!("workspaces.name_hint").into_owned(), cx).key_stop());
        // A free name ready to keep or type over.
        let suggested = WorkspaceStore::global(cx)
            .read(cx)
            .workspaces()
            .free_name(&clean_name(base));
        name.update(cx, |input, cx| {
            input.set_text(suggested, cx);
            input.select_all_text(cx);
        });
        let focus = name.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let events = cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
            InputEvent::Confirm => this.save(window, cx),
            InputEvent::Cancel => this.close(cx),
            InputEvent::Changed => {
                this.error = None;
                cx.notify();
            }
        });
        let mut subscriptions = crate::redraw::follow(crate::redraw::Stores::WORKSPACES, cx);
        subscriptions.push(events);
        Self {
            snapshot,
            name,
            focus: cx.focus_handle(),
            error: None,
            renaming: None,
            rename_error: None,
            leaving: false,
            _subscriptions: subscriptions,
        }
    }

    /// Saves the open tabs under the typed name (replacing a workspace of that name).
    /// Closes the panel without a choice (Esc, a press outside): it fades out.
    fn close(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.leaving, true) {
            cx.emit(PanelEvent::Closed);
        }
    }

    /// The panel's one "go" button and Enter in the name box: while a row is being renamed they
    /// finish that rename, not save the open tabs under the name box's text (#2051).
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.is_some() {
            self.finish_rename(window, cx);
            return;
        }
        self.save_tabs(cx);
    }

    fn save_tabs(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).committed_text();
        let snapshot = self.snapshot.clone();
        let result = WorkspaceStore::global(cx).update(cx, |store, cx| {
            store.update(
                |w| {
                    w.save_layout(
                        &name,
                        snapshot.tabs,
                        snapshot.active,
                        snapshot.pane_layout,
                        snapshot.quad_col_ratio,
                        snapshot.quad_row_ratio,
                        snapshot.quad_active_quadrant,
                        snapshot.pane_names.clone(),
                        snapshot.pane_colors.clone(),
                    )
                },
                cx,
            )
        });
        match result {
            Ok(name) => cx.emit(PanelEvent::Saved(name)),
            Err(problem) => {
                self.error = Some(problem.to_string().into());
                cx.notify();
            }
        }
    }

    fn start_rename(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new(String::new(), cx).key_stop());
        input.update(cx, |input, cx| {
            input.set_text(name.clone(), cx);
            input.select_all_text(cx);
        });
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Confirm => this.finish_rename(window, cx),
            InputEvent::Cancel => this.cancel_rename(window, cx),
            InputEvent::Changed => {
                this.rename_error = None;
                cx.notify();
            }
        });
        self.renaming = Some((name, input, events));
        self.rename_error = None;
        cx.notify();
    }

    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((from, input, _)) = self.renaming.as_ref() else {
            return;
        };
        let (from, to) = (from.clone(), input.read(cx).committed_text());
        let result = WorkspaceStore::global(cx)
            .update(cx, |store, cx| store.update(|w| w.rename(&from, &to), cx));
        match result {
            Ok(to) => {
                cx.emit(PanelEvent::Renamed { from, to });
                self.cancel_rename(window, cx);
            }
            Err(problem) => {
                self.rename_error = Some(problem.to_string().into());
                cx.notify();
            }
        }
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.rename_error = None;
        let focus = self.name.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Puts the open tabs in the workspace `name` in place of the tabs it had, keeping its name
    /// and its place in the list (#445). Only when asked: a workspace is a starting point that
    /// stays as saved. Undo is offered on the toast, as for deleting.
    fn update_with_tabs(&mut self, name: &str, cx: &mut Context<Self>) {
        let snapshot = self.snapshot.clone();
        let before = WorkspaceStore::global(cx).update(cx, |store, cx| {
            let before = store.workspaces().get(name).cloned()?;
            store
                .update(
                    |w| {
                        w.save_layout(
                            &before.name,
                            snapshot.tabs,
                            snapshot.active,
                            snapshot.pane_layout,
                            snapshot.quad_col_ratio,
                            snapshot.quad_row_ratio,
                            snapshot.quad_active_quadrant,
                            snapshot.pane_names.clone(),
                            snapshot.pane_colors.clone(),
                        )
                    },
                    cx,
                )
                .ok()?;
            Some(before)
        });
        if let Some(before) = before {
            cx.emit(PanelEvent::Updated(before));
        }
    }

    /// Deletes the workspace `name`. Undo is offered on the toast, not asked first: it can be
    /// put back as it was.
    fn delete(name: &str, cx: &mut Context<Self>) {
        let taken =
            WorkspaceStore::global(cx).update(cx, |store, cx| store.update(|w| w.take(name), cx));
        if let Some((ix, saved)) = taken {
            cx.emit(PanelEvent::Deleted { ix, saved });
        }
    }

    /// A saved workspace row's detail: its tab count, with the layout first for a preset
    /// saved in a quad (or dual) layout.
    fn row_detail(saved: &SavedWorkspace) -> String {
        let panes: usize = saved.tabs.iter().map(|t| t.panes.len()).sum();
        let tabs_detail = if panes > saved.tabs.len() {
            tn!("workspaces.tabs_split", saved.tabs.len(), panes = panes).into_owned()
        } else {
            tn!("workspaces.tabs", saved.tabs.len()).into_owned()
        };
        match saved.pane_layout {
            Some(layout) if layout != crate::settings::LayoutPreset::ClassicSingle => {
                format!("{} · {tabs_detail}", Workspace::layout_name(layout))
            }
            _ => tabs_detail,
        }
    }

    /// Import/export .qdr buttons under the save row.
    fn qdr_buttons(cx: &mut Context<Self>) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(
                crate::components::Button::new(
                    "workspaces-qdr-import",
                    t!("workspaces.qdr_import").into_owned(),
                )
                .variant(crate::components::ButtonVariant::Standard)
                .size(crate::components::ButtonSize::Regular)
                .key_stop()
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                    cx.emit(PanelEvent::ImportQdr);
                })),
            )
            .child(
                crate::components::Button::new(
                    "workspaces-qdr-export",
                    t!("workspaces.qdr_export_current").into_owned(),
                )
                .variant(crate::components::ButtonVariant::Standard)
                .size(crate::components::ButtonSize::Regular)
                .key_stop()
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                    cx.emit(PanelEvent::ExportQdrCurrent);
                })),
            )
    }

    /// A row's hover actions: update, rename, export .qdr, delete.
    fn row_actions(
        ix: usize,
        group: SharedString,
        name: &str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let update = name.to_owned();
        let rename = name.to_owned();
        let export = name.to_owned();
        let delete = name.to_owned();
        div()
            .flex()
            .flex_none()
            .gap(theme::s_2())
            .invisible()
            .group_hover(group, gpui::Styled::visible)
            .child(
                row_button(("ws-update", ix), Icon::Refresh, t!("workspaces.update")).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.update_with_tabs(&update, cx);
                    }),
                ),
            )
            .child(
                row_button(("ws-rename", ix), Icon::Rename, t!("workspaces.rename")).on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        cx.stop_propagation();
                        this.start_rename(rename.clone(), window, cx);
                    }),
                ),
            )
            .child(
                row_button(
                    ("ws-export", ix),
                    Icon::External,
                    t!("workspaces.qdr_export"),
                )
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    cx.emit(PanelEvent::ExportQdrSaved(export.clone()));
                })),
            )
            .child(
                row_button(("ws-delete", ix), Icon::Trash, t!("workspaces.delete")).on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        Self::delete(&delete, cx);
                    }),
                ),
            )
    }

    fn render_row(
        &self,
        ix: usize,
        saved: &SavedWorkspace,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let renaming = self
            .renaming
            .as_ref()
            .filter(|(name, _, _)| *name == saved.name)
            .map(|(_, input, _)| input.clone());
        if let Some(input) = renaming {
            return div()
                .flex()
                .flex_col()
                .gap(theme::s_4())
                .child(field(&input, window, cx))
                .children(self.rename_error.clone().map(crate::components::error_line))
                .into_any_element();
        }
        let group = SharedString::from(format!("ws-row-{ix}"));
        let open = saved.name.clone();
        let detail = Self::row_detail(saved);
        let spoken = (saved.name.clone(), detail.clone());
        div()
            .id(("ws-row", ix))
            .debug_selector(move || format!("ws-row-{ix}"))
            .a11y_lazy(gpui::Role::ListItem, move || {
                crate::a11y::item_label(&spoken.0, &[&spoken.1])
            })
            .group(group.clone())
            .h(theme::h_row())
            .px(theme::s_8())
            .flex()
            .items_center()
            .gap(theme::s_8())
            .rounded(theme::r_8())
            .cursor_pointer()
            .hover(|s| s.bg(theme::wash()))
            .child(
                svg()
                    .path(Icon::Workspaces.path())
                    .size(theme::icon())
                    .flex_none()
                    .text_color(theme::text_muted()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(saved.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_subtle())
                    .child(detail),
            )
            .child(Self::row_actions(ix, group, &saved.name, cx))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.emit(PanelEvent::Open(open.clone()));
            }))
            .into_any_element()
    }
}

/// A text field in the panel, growing with its row.
fn field(input: &Entity<TextInput>, window: &Window, cx: &App) -> impl IntoElement {
    crate::components::field(input, window, cx)
        .flex_1()
        .min_w_0()
}

/// A saved workspace's update, rename and delete buttons: 24 px icon buttons with their tooltip.
fn row_button(
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    tip: impl std::fmt::Display,
) -> crate::components::IconButton {
    let tip = tip.to_string();
    crate::components::IconButton::new(id, icon, tip.clone())
        .size(crate::components::IconButtonSize::Compact)
        .icon_color(theme::text_subtle())
        .tooltip(crate::workspace::tooltip(tip))
}

impl Render for WorkspacesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::redraw::drawing(cx.entity_id());
        let list: Vec<SavedWorkspace> = WorkspaceStore::global(cx)
            .read(cx)
            .workspaces()
            .list()
            .to_vec();
        let typed = clean_name(self.name.read(cx).text());
        let replaces = list
            .iter()
            .any(|w| w.name.to_lowercase() == typed.to_lowercase());
        let rows: Vec<gpui::AnyElement> = list
            .iter()
            .enumerate()
            .map(|(ix, saved)| self.render_row(ix, saved, window, cx))
            .collect();
        let empty = rows.is_empty();
        crate::components::Dialog::new("workspaces-panel", t!("workspaces.title").into_owned())
            .width(crate::components::DialogWidth::Form)
            .message(t!("workspaces.intro").into_owned())
            .leaving(self.leaving.then(|| "workspaces-leave".into()))
            .focus_scope(&self.focus)
            .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, _, cx| this.close(cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::s_8())
                    .child(field(&self.name, window, cx))
                    .child(
                        // Beside the name box, at its height.
                        crate::components::Button::new(
                            "workspaces-save",
                            if self.renaming.is_some() {
                                t!("workspaces.rename").into_owned()
                            } else if replaces {
                                t!("workspaces.replace").into_owned()
                            } else {
                                t!("workspaces.save").into_owned()
                            },
                        )
                        .variant(crate::components::ButtonVariant::Primary)
                        .size(crate::components::ButtonSize::Regular)
                        .key_stop()
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.save(window, cx)),
                        ),
                    ),
            )
            .child(Self::qdr_buttons(cx))
            // Read out as it appears: a screen reader hears why the name was refused.
            .children(self.error.clone().map(|error| {
                div()
                    .id("workspaces-error")
                    .a11y_live(gpui::Role::Alert, error.clone())
                    .child(crate::components::error_line(error))
            }))
            .child(
                theme::type_panel_label(div().pt(theme::s_4()))
                    .child(t!("workspaces.saved").into_owned()),
            )
            .child(
                div()
                    .id("workspaces-list")
                    .max_h(crate::theme::scaled_px(320.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(theme::s_2())
                    .when(empty, |d| {
                        d.child(
                            div()
                                .h(theme::h_row())
                                .px(theme::s_8())
                                .flex()
                                .items_center()
                                .text_color(theme::text_subtle())
                                .child(t!("workspaces.none").into_owned()),
                        )
                    })
                    .children(rows),
            )
    }
}

impl Focusable for WorkspacesPanel {
    fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        self.name.read(cx).focus_handle(cx)
    }
}
