// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Q-Dir quad layouts: four quadrants in one window (2×2 or four columns), each quadrant with
//! its own tab strip, tab list and active tab.
//!
//! The tab list stays flat (`Workspace::tabs`); every tab carries its quadrant (0..=3). In a
//! quad layout the list is grouped by quadrant, pinned tabs first within their quadrant, so
//! the sidebar shows the same grouping (with a Q1–Q4 badge) and the quadrant strips are
//! views over the same list. In classic layouts the grouping is dormant: pinned tabs are the
//! list's prefix as before, and the quadrant assignment is kept for the next quad visit.
//! A quadrant is never empty in a quad layout: entering quad, closing a quadrant's last tab
//! and moving its last tab away all leave a fresh Home tab behind.

use gpui::{
    AnyElement, App, AppContext as _, Context, DragMoveEvent, Entity, Focusable as _, MouseButton,
    MouseDownEvent, MouseMoveEvent, Subscription, Window, div, prelude::*,
};

use super::sidebar::{SidebarAction, SidebarRow};
use super::{DraggedTab, Tab, Workspace, home, sidebar};
use crate::assets::Icon;
use crate::components::{IconButton, IconButtonSize};
use crate::settings::LayoutPreset;
use crate::splitter::{DragEnd, Splitter};
use crate::theme;
use crate::workspace::TooltipBelowExt as _;

/// The quadrants, in reading order: top-left, top-right, bottom-left, bottom-right (2×2),
/// or left to right (four columns).
pub(super) const QUADRANTS: usize = 4;

/// The pane after `quadrant` in `delta` steps among `count` shown panes, wrapping.
const fn stepped_quadrant(quadrant: usize, delta: isize, count: usize) -> usize {
    (quadrant.cast_signed() + delta).rem_euclid(count.cast_signed()) as usize
}

/// A pane being renamed in its badge: the pane index and the box typed in.
pub(super) struct PaneRename {
    quadrant: usize,
    /// Typing a custom color hex instead of a name.
    color: bool,
    input: Entity<crate::text_input::TextInput>,
    _subscriptions: [Subscription; 2],
}

/// A divider ratio kept usable: finite and leaving both sides room.
fn clamp_ratio(ratio: f32) -> f32 {
    if ratio.is_finite() {
        ratio.clamp(0.15, 0.85)
    } else {
        0.5
    }
}

/// Where quadrant `quadrant`'s tabs sit in a grouped list of quadrant assignments: the
/// half-open range, or the empty range at the spot the group would go.
fn quadrant_span(quadrants: &[usize], quadrant: usize) -> (usize, usize) {
    let start = quadrants
        .iter()
        .position(|&q| q >= quadrant)
        .unwrap_or(quadrants.len());
    let end = quadrants
        .iter()
        .rposition(|&q| q == quadrant)
        .map_or(start, |ix| ix + 1);
    (start, end)
}

impl Workspace {
    #[cfg(test)]
    pub(crate) const fn layout(&self) -> LayoutPreset {
        self.layout
    }

    pub(super) const fn is_quad(&self) -> bool {
        self.layout.is_quad()
    }

    /// Panes the current layout shows (3 or 4 in multi-pane layouts).
    pub(super) const fn pane_count(&self) -> usize {
        self.layout.pane_count()
    }

    /// Pane `quadrant`'s label: its custom name, or Q1..Q4.
    pub(crate) fn pane_label(&self, quadrant: usize) -> String {
        self.pane_names
            .get(quadrant)
            .and_then(|name| name.as_deref())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map_or_else(
                || t!("quad.quadrant", n = quadrant + 1).into_owned(),
                str::to_owned,
            )
    }

    /// The pane names as saved: trailing unnamed panes left out, none at all empty.
    pub(super) fn pane_names_snapshot(&self) -> Vec<Option<String>> {
        let last = self
            .pane_names
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |ix| ix + 1);
        self.pane_names[..last].to_vec()
    }

    /// Adopts saved pane names (shared by pane index across layouts).
    pub(super) fn set_pane_names(&mut self, names: &[Option<String>]) {
        self.pane_names = [None, None, None, None];
        for (slot, name) in self.pane_names.iter_mut().zip(names) {
            *slot = name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned);
        }
    }

    /// The pane colors as saved: trailing uncolored panes left out.
    pub(super) fn pane_colors_snapshot(&self) -> Vec<Option<String>> {
        let last = self
            .pane_colors
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |ix| ix + 1);
        self.pane_colors[..last].to_vec()
    }

    /// Adopts saved pane colors (shared by pane index; unreadable specs dropped).
    pub(super) fn set_pane_colors(&mut self, colors: &[Option<String>]) {
        self.pane_colors = [None, None, None, None];
        for (slot, color) in self.pane_colors.iter_mut().zip(colors) {
            *slot = color
                .as_deref()
                .filter(|spec| crate::settings::PaneColor::parse(spec).is_some())
                .map(str::to_owned);
        }
    }

    /// Pane `quadrant`'s color, if it has a readable one.
    pub(super) fn pane_color(&self, quadrant: usize) -> Option<crate::settings::PaneColor> {
        self.pane_colors
            .get(quadrant)
            .and_then(|spec| spec.as_deref())
            .and_then(crate::settings::PaneColor::parse)
    }

    /// Sets pane `quadrant`'s color spec (`None` clears; unreadable is ignored).
    pub(crate) fn set_pane_color(&mut self, quadrant: usize, spec: Option<String>) {
        if let Some(slot) = self.pane_colors.get_mut(quadrant) {
            *slot = spec.filter(|spec| crate::settings::PaneColor::parse(spec).is_some());
        }
    }

    /// The pane-color submenu rows: spectrum-balanced solid colors, harmonious
    /// gradients (diagonal by default), custom hex, and clear; the current one checked.
    pub(crate) fn pane_color_rows(&self, quadrant: usize) -> Vec<SidebarRow> {
        use crate::settings::{PaneColor, PaneGradientDir};
        let current = self.pane_colors.get(quadrant).cloned().flatten();
        let mut rows: Vec<SidebarRow> = arke_ui::theme::PANE_PRESETS
            .into_iter()
            .map(|(name, color)| {
                let spec = PaneColor::spec(color);
                (
                    match name {
                        "blue" => t!("quad.pane_preset_blue"),
                        "cyan" => t!("quad.pane_preset_cyan"),
                        "teal" => t!("quad.pane_preset_teal"),
                        "green" => t!("quad.pane_preset_green"),
                        "orange" => t!("quad.pane_preset_orange"),
                        "red" => t!("quad.pane_preset_red"),
                        "purple" => t!("quad.pane_preset_purple"),
                        _ => t!("quad.pane_preset_pink"),
                    }
                    .into_owned()
                    .into(),
                    SidebarAction::SetPaneColor {
                        quadrant,
                        current: current.as_deref() == Some(spec.as_str()),
                        spec: Some(spec),
                    },
                )
            })
            .collect();
        rows.extend(
            arke_ui::theme::PANE_GRADIENTS
                .into_iter()
                .map(|(name, from, to)| {
                    let spec = PaneColor::gradient_spec(from, to, PaneGradientDir::Diag);
                    (
                        match name {
                            "sunset" => t!("quad.pane_gradient_sunset"),
                            "ocean" => t!("quad.pane_gradient_ocean"),
                            "aurora" => t!("quad.pane_gradient_aurora"),
                            "flame" => t!("quad.pane_gradient_flame"),
                            "forest" => t!("quad.pane_gradient_forest"),
                            _ => t!("quad.pane_gradient_lavender"),
                        }
                        .into_owned()
                        .into(),
                        SidebarAction::SetPaneColor {
                            quadrant,
                            current: current.as_deref() == Some(spec.as_str()),
                            spec: Some(spec),
                        },
                    )
                }),
        );
        rows.push((
            t!("quad.pane_color_custom").into_owned().into(),
            SidebarAction::PaneColorCustom(quadrant),
        ));
        rows.push((
            t!("quad.color_none").into_owned().into(),
            SidebarAction::SetPaneColor {
                quadrant,
                spec: None,
                current: current.is_none(),
            },
        ));
        rows
    }

    /// The pane badge's menu: rename, and the pane-color submenu.
    pub(super) fn pane_menu_rows(quadrant: usize) -> Vec<SidebarRow> {
        vec![
            (
                t!("quad.rename_pane").into_owned().into(),
                SidebarAction::RenamePane(quadrant),
            ),
            (
                t!("quad.pane_color").into_owned().into(),
                SidebarAction::PaneColorMenu(quadrant),
            ),
        ]
    }

    /// Sets tab `tab`'s color mark (`None` clears it).
    pub(crate) fn set_tab_color(&mut self, tab: usize, color: Option<crate::settings::TabColor>) {
        if let Some(tab) = self.tabs.get_mut(tab) {
            tab.color = color;
        }
    }

    /// Renames pane `quadrant`; empty brings back Q1..Q4.
    pub(crate) fn rename_pane(&mut self, quadrant: usize, name: &str) {
        if let Some(slot) = self.pane_names.get_mut(quadrant) {
            let name = name.trim();
            *slot = (!name.is_empty()).then(|| name.chars().take(24).collect());
        }
    }

    /// Starts renaming pane `quadrant` in its badge (double-click / right-click).
    pub(super) fn start_pane_rename(
        &mut self,
        quadrant: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_pane_edit(quadrant, false, window, cx);
    }

    /// Types a custom pane color (`#RRGGBB`, or `grad:#..:#..:right|down|diag`)
    /// in the badge; an unreadable value keeps the old color.
    pub(super) fn start_pane_color_custom(
        &mut self,
        quadrant: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_pane_edit(quadrant, true, window, cx);
    }

    fn start_pane_edit(
        &mut self,
        quadrant: usize,
        color: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = if color {
            self.pane_colors[quadrant.min(QUADRANTS - 1)]
                .clone()
                .unwrap_or_else(|| "#".to_owned())
        } else {
            self.pane_names[quadrant.min(QUADRANTS - 1)]
                .clone()
                .unwrap_or_default()
        };
        let input = cx.new(|cx| {
            let mut input = crate::text_input::TextInput::new("", cx);
            input.set_text(text, cx);
            input.select_all_text(cx);
            input
        });
        let focus = input.read(cx).focus_handle(cx);
        let subscriptions = [
            cx.subscribe_in(
                &input,
                window,
                |this, _, event: &crate::text_input::InputEvent, window, cx| match event {
                    crate::text_input::InputEvent::Confirm => {
                        this.commit_pane_rename(window, cx);
                    }
                    crate::text_input::InputEvent::Cancel => {
                        this.pane_rename = None;
                        this.focus_active(window, cx);
                        cx.notify();
                    }
                    crate::text_input::InputEvent::Changed => {}
                },
            ),
            cx.on_blur(&focus, window, |this, window, cx| {
                this.commit_pane_rename(window, cx);
            }),
        ];
        self.pane_rename = Some(PaneRename {
            quadrant,
            color,
            input,
            _subscriptions: subscriptions,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn commit_pane_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.pane_rename.take() else {
            return;
        };
        let typed = rename.input.read(cx).committed_text();
        if rename.color {
            if typed.trim().is_empty() {
                self.set_pane_color(rename.quadrant, None);
            } else if crate::settings::PaneColor::parse(typed.trim()).is_some() {
                self.set_pane_color(rename.quadrant, Some(typed.trim().to_owned()));
            }
        } else {
            self.rename_pane(rename.quadrant, &typed);
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// The tab indices of quadrant `quadrant`, in list order.
    pub(super) fn quadrant_tabs(&self, quadrant: usize) -> Vec<usize> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.quadrant == quadrant)
            .map(|(ix, _)| ix)
            .collect()
    }

    /// The half-open range of quadrant `quadrant`'s group in the tab list.
    pub(super) fn quadrant_span(&self, quadrant: usize) -> (usize, usize) {
        let quadrants: Vec<usize> = self.tabs.iter().map(|tab| tab.quadrant).collect();
        quadrant_span(&quadrants, quadrant)
    }

    /// Quadrant `quadrant`'s active tab: the remembered one while it is still there, else
    /// its first tab.
    pub(super) fn quadrant_active_ix(&self, quadrant: usize) -> Option<usize> {
        if let Some(id) = self.quad_active_tabs[quadrant.min(QUADRANTS - 1)]
            && let Some(ix) = self
                .tabs
                .iter()
                .position(|tab| tab.id == id && tab.quadrant == quadrant)
        {
            return Some(ix);
        }
        self.tabs.iter().position(|tab| tab.quadrant == quadrant)
    }

    /// The active tab changed: the active quadrant and its remembered tab follow it.
    pub(super) fn note_active_tab(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            self.quad_active_quadrant = tab.quadrant.min(QUADRANTS - 1);
            self.quad_active_tabs[self.quad_active_quadrant] = Some(tab.id);
        }
    }

    /// Groups the tab list for the layout: by quadrant with pinned first in each (quad), or
    /// pinned first overall (classic). Stable, so order inside a group is kept, and the
    /// active tab stays the same tab.
    pub(super) fn sort_tabs_for_layout(&mut self) {
        let active_id = self.tabs.get(self.active).map(|tab| tab.id);
        if self.is_quad() {
            self.tabs.sort_by_key(|tab| (tab.quadrant, !tab.pinned));
        } else {
            self.tabs.sort_by_key(|tab| !tab.pinned);
        }
        self.active = self
            .tabs
            .iter()
            .position(|tab| Some(tab.id) == active_id)
            .unwrap_or(0);
        self.note_active_tab();
    }

    /// Applies a layout preset. Tabs are never lost: entering quad turns a split tab's
    /// second pane into a tab of its own in the same quadrant and fills empty quadrants
    /// with a Home tab; leaving quad keeps every tab and its quadrant assignment.
    pub(crate) fn apply_layout(
        &mut self,
        layout: LayoutPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match layout {
            LayoutPreset::DualColumns
            | LayoutPreset::TripleLeft
            | LayoutPreset::TripleRight
            | LayoutPreset::TripleColumns
            | LayoutPreset::QuadGrid
            | LayoutPreset::QuadColumns => {
                // If coming from upstream 0.15.0's two-sided tab strips (tabs on top), map
                // left-side tabs to Q1 and right-side tabs to Q2 before normalizing quadrants.
                if let Some(sides) = self.sides.take() {
                    for tab in &mut self.tabs {
                        tab.quadrant = usize::from(tab.right);
                        tab.right = false;
                    }
                    self.quad_active_tabs[0] = Some(sides.shown[0]);
                    self.quad_active_tabs[1] = Some(sides.shown[1]);
                }
                self.layout = layout;
                self.normalize_split_tabs(cx);
                // Tabs beyond the shown panes (Q4 in a three-pane layout) stay
                // dormant with their assignment; if the keyboard was there, it
                // moves to the last shown pane. Returning to four panes restores.
                if self
                    .tabs
                    .get(self.active)
                    .is_some_and(|tab| tab.quadrant >= layout.pane_count())
                    && let Some(ix) = self.quadrant_active_ix(layout.pane_count() - 1)
                {
                    self.active = ix;
                }
                self.sort_tabs_for_layout();
                self.ensure_quadrants(window, cx);
                self.sort_tabs_for_layout();
                if Self::quad_shared_preview_enabled(cx) {
                    let preview_on = self.active_view().read(cx).display.preview_pane;
                    let views: Vec<gpui::Entity<crate::explorer::Explorer>> = self
                        .tabs
                        .iter()
                        .flat_map(|t| t.panes.iter().map(|p| p.view.clone()))
                        .collect();
                    for view in views {
                        view.update(cx, |e, cx| e.set_preview_pane(preview_on, cx));
                    }
                }
            }
            LayoutPreset::ClassicSingle => {
                self.layout = layout;
                // The active tab shows one pane; its other side becomes a tab, not a loss.
                if self.tabs.get(self.active).is_some_and(Tab::is_split) {
                    self.detach_split_pane(self.active, cx);
                }
                self.sort_tabs_for_layout();
                self.settle_tabs(cx);
            }
            LayoutPreset::ClassicDual => {
                self.layout = layout;
                self.sort_tabs_for_layout();
                self.settle_tabs(cx);
                if self
                    .tabs
                    .get(self.active)
                    .is_some_and(|tab| !tab.is_split())
                    && self.sides.is_none()
                {
                    let path = self.current_dir(cx);
                    let active = self.active;
                    self.split_tab(active, path, window, cx);
                    return;
                }
            }
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Ctrl+Alt+Q: the next layout preset.
    pub(super) fn cycle_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_layout(self.layout.next(), window, cx);
    }

    /// Every split tab becomes two tabs in the same quadrant (quad tabs have one pane).
    /// The tab the keyboard was on stays the active one.
    fn normalize_split_tabs(&mut self, cx: &mut Context<Self>) {
        let active_view = self.active_view().entity_id();
        let mut ix = 0;
        while ix < self.tabs.len() {
            if self.tabs[ix].is_split() {
                self.detach_split_pane(ix, cx);
            }
            ix += 1;
        }
        if let Some(ix) = self
            .tabs
            .iter()
            .position(|tab| tab.panes.iter().any(|p| p.view.entity_id() == active_view))
        {
            self.active = ix;
        }
    }

    /// Tab `ix`'s second pane becomes a tab of its own right after it, in the same
    /// quadrant. A tab put together from two (`merged`) gives the dragged tab its id, pin
    /// and name back.
    fn detach_split_pane(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get_mut(ix).filter(|tab| tab.is_split()) else {
            return;
        };
        let quadrant = tab.quadrant;
        let merged = tab.merged.take();
        tab.pair.synced = false;
        let had_compare = tab.pair.compare.take().is_some();
        let mut pane = tab.panes.remove(1);
        pane.free = false;
        tab.active_pane = 0;
        if had_compare {
            for half in [&tab.panes[0], &pane] {
                half.view.update(cx, |e, cx| e.set_compare(None, cx));
            }
        }
        let mut back = Tab::new(pane);
        back.quadrant = quadrant;
        if let Some(merged) = merged {
            if merged.carried {
                self.tabs[ix].pinned = false;
                self.tabs[ix].name = None;
            }
            back.id = merged.id;
            back.pinned = merged.pinned;
            back.name = merged.name;
        }
        self.release_tab_widths();
        self.tabs.insert(ix + 1, back);
        self.sync_locks(cx);
    }

    /// A quad layout never shows an empty quadrant: each one without a tab gets a Home tab.
    pub(super) fn ensure_quadrants(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_quad() {
            return;
        }
        for quadrant in 0..self.pane_count() {
            if self.tabs.iter().any(|tab| tab.quadrant == quadrant) {
                continue;
            }
            let at = self.quadrant_span(quadrant).0;
            let ix = self.insert_tab_in_quadrant(home(), quadrant, at, false, window, cx);
            if let Some(tab) = self.tabs.get(ix) {
                self.quad_active_tabs[quadrant] = Some(tab.id);
            }
        }
    }

    /// Keyboard to quadrant `quadrant`'s active tab (quad layouts).
    pub(crate) fn focus_quadrant(
        &mut self,
        quadrant: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_quad() || quadrant >= self.pane_count() {
            return;
        }
        if let Some(ix) = self.quadrant_active_ix(quadrant) {
            self.activate(ix, window, cx);
        }
    }

    /// Keyboard to the next/previous quadrant (quad layouts).
    pub(super) fn focus_stepped_quadrant(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let quadrant = stepped_quadrant(self.quad_active_quadrant, delta, self.pane_count());
        self.focus_quadrant(quadrant, window, cx);
    }

    /// Moves tab `ix` to quadrant `quadrant`, at the end of its group (after its pinned
    /// tabs when the tab is pinned), and shows it there. A quadrant left empty gets a
    /// Home tab. Already there: it just comes to the front (the menu and keyboard
    /// gestures; a drop positions the tab with [`Self::move_tab_to_quadrant_at`]).
    pub(crate) fn move_tab_to_quadrant(
        &mut self,
        ix: usize,
        quadrant: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .tabs
            .get(ix)
            .is_some_and(|tab| tab.quadrant == quadrant)
        {
            self.activate(ix, window, cx);
            return;
        }
        self.move_tab_to_quadrant_at(ix, quadrant, None, window, cx);
    }

    /// Drops tab `ix` into quadrant `quadrant` before the tab `before` there (`None`:
    /// the end of its group), kept on its side of that quadrant's pinned tabs. Within
    /// its own quadrant this is the strip reorder and the active tab stays the active
    /// one; across quadrants the moved tab is shown there, and a quadrant left empty
    /// gets a Home tab.
    pub(crate) fn move_tab_to_quadrant_at(
        &mut self,
        ix: usize,
        quadrant: usize,
        before: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if quadrant >= self.pane_count() {
            return;
        }
        let Some(tab) = self.tabs.get(ix) else {
            return;
        };
        let (from, id, pinned) = (tab.quadrant, tab.id, tab.pinned);
        let active_id = self.tabs.get(self.active).map(|tab| tab.id);
        if from != quadrant
            && self.is_quad()
            && from < self.pane_count()
            && self.quadrant_tabs(from).len() <= 1
        {
            let at = self.quadrant_span(from).1;
            let replacement = self.insert_tab_in_quadrant(home(), from, at, false, window, cx);
            if let Some(tab) = self.tabs.get(replacement) {
                self.quad_active_tabs[from] = Some(tab.id);
            }
        }
        let Some(ix) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let mut tab = self.tabs.remove(ix);
        tab.quadrant = quadrant;
        // Where it lands: before that tab, else the end of the quadrant's group,
        // clamped to its side of the quadrant's pinned tabs.
        let (start, end) = self.quadrant_span(quadrant);
        let pinned_count = self
            .tabs
            .iter()
            .filter(|t| t.quadrant == quadrant && t.pinned)
            .count();
        let at = before
            .and_then(|before| {
                self.tabs
                    .iter()
                    .position(|t| t.id == before && t.quadrant == quadrant)
            })
            .unwrap_or(end);
        let at = if pinned {
            at.clamp(start, start + pinned_count)
        } else {
            at.clamp(start + pinned_count, end)
        };
        self.tabs.insert(at, tab);
        if from == quadrant {
            // A reorder: the keyboard stays on the tab it was on.
            if let Some(ix) = active_id.and_then(|id| self.tabs.iter().position(|t| t.id == id)) {
                self.active = ix;
            }
            self.note_active_tab();
            cx.notify();
        } else if let Some(ix) = self.tabs.iter().position(|tab| tab.id == id) {
            self.activate(ix, window, cx);
        }
    }

    /// A dragged tab over pane `quadrant`'s tab `over`: the insertion line goes
    /// before or after it by the pointer's side of its midline.
    fn on_quadrant_tab_drag_move(
        &mut self,
        quadrant: usize,
        over: u64,
        e: &DragMoveEvent<DraggedTab>,
        cx: &mut Context<Self>,
    ) {
        if self.tab_drag.tab.is_none() || !e.bounds.contains(&e.event.position) {
            return;
        }
        let tabs = self.quadrant_tabs(quadrant);
        let Some(pos) = tabs.iter().position(|&ix| self.tabs[ix].id == over) else {
            return;
        };
        let before = if e.event.position.x < e.bounds.center().x {
            Some(over)
        } else {
            tabs.get(pos + 1).map(|&ix| self.tabs[ix].id)
        };
        if self.tab_drag.quadrant_drop != Some((quadrant, before)) {
            self.tab_drag.quadrant_drop = Some((quadrant, before));
            cx.notify();
        }
    }

    /// A tab let go on pane `quadrant`'s strip: it lands at the insertion line, or
    /// appends when the line is not in this strip (its empty space, reached without
    /// crossing a tab).
    fn drop_tab_on_quadrant_strip(
        &mut self,
        quadrant: usize,
        dragged: &DraggedTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A tab's drop also reaches the strip and pane under it: the first
        // handler takes the drag, the rest see none and leave it alone.
        let Some(from) = self.tab_drag.tab.take() else {
            return;
        };
        let _ = dragged;
        let before = match self.tab_drag.quadrant_drop.take() {
            Some((q, before)) if q == quadrant => before,
            _ => None,
        };
        self.tab_drag.tabs_origin = None;
        if let Some(tab) = self.tabs.get(from) {
            self.tab_drag
                .tabs
                .settle(tab.id, window.mouse_position(), 1.);
        }
        self.move_tab_to_quadrant_at(from, quadrant, before, window, cx);
    }

    /// The active tab to the next/previous quadrant (quad layouts).
    pub(super) fn move_active_tab_stepped_quadrant(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_quad() {
            return;
        }
        let quadrant = stepped_quadrant(self.tabs[self.active].quadrant, delta, self.pane_count());
        self.move_tab_to_quadrant(self.active, quadrant, window, cx);
    }

    /// A new tab in quadrant `quadrant`, on its active tab's folder, shown there.
    pub(super) fn new_tab_in_quadrant(
        &mut self,
        quadrant: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self
            .quadrant_active_ix(quadrant)
            .and_then(|ix| {
                self.tabs[ix]
                    .view()
                    .read(cx)
                    .display_path()
                    .map(std::path::Path::to_path_buf)
            })
            .unwrap_or_else(home);
        let at = self.quadrant_span(quadrant).1;
        self.insert_tab_in_quadrant(path, quadrant, at, true, window, cx);
    }

    /// The other visible panes in a 3- or 4-pane layout, with their labels and active folders
    /// (`None` while a pane shows Home or a page).
    pub(super) fn quadrant_peers(
        &self,
        quadrant: usize,
        cx: &App,
    ) -> Vec<crate::explorer::QuadPeer> {
        let mut peers = Vec::new();
        for q in 0..self.pane_count() {
            if q == quadrant {
                continue;
            }
            let path = self
                .quadrant_active_ix(q)
                .filter(|&ix| self.tab_page(ix, cx).is_none())
                .and_then(|ix| {
                    self.tabs[ix]
                        .view()
                        .read(cx)
                        .current_path()
                        .map(std::path::Path::to_path_buf)
                });
            let pane = self.pane_label(q);
            let label = match &path {
                Some(p) => {
                    let folder = p.file_name().filter(|n| !n.is_empty()).map_or_else(
                        || arke_core::path::shown_text(p),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    format!("{pane} — {folder}")
                }
                None => pane,
            };
            peers.push(crate::explorer::QuadPeer {
                quadrant: q,
                label,
                path,
            });
        }
        peers
    }

    /// The layout's name, for tooltips and the saved-workspaces list.
    pub(super) fn layout_name(layout: LayoutPreset) -> String {
        match layout {
            LayoutPreset::ClassicSingle => t!("quad.layout_classic_single"),
            LayoutPreset::ClassicDual | LayoutPreset::DualColumns => t!("quad.layout_classic_dual"),
            LayoutPreset::TripleLeft => t!("quad.layout_triple_left"),
            LayoutPreset::TripleRight => t!("quad.layout_triple_right"),
            LayoutPreset::TripleColumns => t!("quad.layout_triple_columns"),
            LayoutPreset::QuadGrid => t!("quad.layout_quad_grid"),
            LayoutPreset::QuadColumns => t!("quad.layout_quad_columns"),
        }
        .into_owned()
    }

    /// The layout presets as menu rows, the current one checked: the layout button's
    /// dropdown and the Tabs heading's menu share them.
    pub(crate) fn layout_menu_rows(current: LayoutPreset) -> Vec<SidebarRow> {
        [
            LayoutPreset::ClassicSingle,
            LayoutPreset::DualColumns,
            LayoutPreset::TripleLeft,
            LayoutPreset::TripleRight,
            LayoutPreset::TripleColumns,
            LayoutPreset::QuadGrid,
            LayoutPreset::QuadColumns,
        ]
        .into_iter()
        .map(|layout| {
            (
                Self::layout_name(layout).into(),
                SidebarAction::SetLayout {
                    layout,
                    current: layout == current
                        || (layout == LayoutPreset::DualColumns
                            && current == LayoutPreset::ClassicDual),
                },
            )
        })
        .collect()
    }

    /// The tab-color submenu rows: the palette plus clear, current checked.
    pub(crate) fn tab_color_rows(&self, tab: usize) -> Vec<SidebarRow> {
        let current = self.tabs.get(tab).and_then(|t| t.color);
        let mut rows: Vec<SidebarRow> = crate::settings::TabColor::ALL
            .into_iter()
            .map(|color| {
                (
                    match color {
                        crate::settings::TabColor::Red => t!("quad.color_red"),
                        crate::settings::TabColor::Orange => t!("quad.color_orange"),
                        crate::settings::TabColor::Yellow => t!("quad.color_yellow"),
                        crate::settings::TabColor::Green => t!("quad.color_green"),
                        crate::settings::TabColor::Teal => t!("quad.color_teal"),
                        crate::settings::TabColor::Blue => t!("quad.color_blue"),
                        crate::settings::TabColor::Purple => t!("quad.color_purple"),
                        crate::settings::TabColor::Pink => t!("quad.color_pink"),
                    }
                    .into_owned()
                    .into(),
                    SidebarAction::SetTabColor {
                        tab,
                        color: Some(color),
                        current: current == Some(color),
                    },
                )
            })
            .collect();
        rows.push((
            t!("quad.color_none").into_owned().into(),
            SidebarAction::SetTabColor {
                tab,
                color: None,
                current: current.is_none(),
            },
        ));
        rows
    }

    /// Whether the pane-layout button was hidden from the layout editor: it isn't drawn then,
    /// except faded while the layout editor is open so it can be shown again.
    pub(super) fn pane_layout_hidden(cx: &App) -> bool {
        crate::settings::SettingsStore::try_global(cx).is_some_and(|s| {
            crate::layout::is_hidden(crate::layout::Item::PaneLayout, &s.read(cx).settings)
        })
    }

    /// The pane-layout button wrapped for the layout editor (`Item::PaneLayout`, hide/show in
    /// place like `Item::SidebarToggle`). Always placed right before `tab_layout_button`.
    pub(super) fn pane_layout_button_for(
        layout: LayoutPreset,
        workspace: gpui::WeakEntity<Self>,
        cx: &App,
    ) -> Option<AnyElement> {
        let editing = crate::layout::marks::on();
        let hidden = Self::pane_layout_hidden(cx);
        if !editing && hidden {
            return None;
        }
        let ws = workspace.clone();
        let el = crate::layout::marks::mark(
            div().flex_none(),
            crate::layout::marks::Mark::Item(crate::layout::Item::PaneLayout),
        )
        .when(hidden, |d| d.opacity(0.35))
        .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            let _ = ws.update(cx, |this, cx| {
                let mut items = super::arrange::item_rows(crate::layout::Item::PaneLayout, &[]);
                items.extend(super::arrange::area_rows(crate::layout::Area::Nav, cx));
                items.push(super::arrange::edit_row());
                this.open_sidebar_menu(e.position, items, cx);
            });
        })
        .child(Self::layout_menu_button_for(layout, workspace, cx));
        Some(el.into_any_element())
    }

    /// [`Self::pane_layout_button_for`] for `Workspace` render methods.
    pub(super) fn pane_layout_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        Self::pane_layout_button_for(self.layout, cx.entity().downgrade(), cx)
    }

    /// The layout button (paired right before `tab_layout_button`): opens a dropdown of
    /// the layouts to pick from, the current one checked. Its tooltip names the layout now and
    /// the key that cycles it (Ctrl+Alt+Q still cycles).
    pub(super) fn layout_menu_button_for(
        layout: LayoutPreset,
        workspace: gpui::WeakEntity<Self>,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let label = t!("quad.cycle_layout", layout = Self::layout_name(layout)).into_owned();
        let tip = crate::commands::with_key(label.clone(), "cycle_layout", cx);
        IconButton::new("layout-menu", Icon::ViewGrid, label)
            .size(IconButtonSize::Compact)
            .icon_color(if layout.is_quad() {
                theme::signal()
            } else {
                theme::text_subtle()
            })
            .into_div()
            .when_some(crate::commands::key_now("cycle_layout", cx), |d, key| {
                d.aria_keyshortcuts(key)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |e: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                let position = e.position();
                let _ = workspace.update(cx, |this, cx| {
                    let items = Self::layout_menu_rows(this.layout);
                    this.open_sidebar_menu(position, items, cx);
                });
            })
            .tooltip_below(tip)
    }

    /// The quad content area: four quadrants (each with its tab strip over its active tab),
    /// plus an optional shared preview panel on the right following the active quadrant.
    #[expect(clippy::too_many_lines, reason = "one arm per multi-pane layout shape")]
    pub(super) fn render_quad(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let gap = theme::paper_gap();
        let reserve = self
            .shared_preview
            .map_or(gpui::px(0.), crate::explorer::SharedPreview::reserve);
        let grid = if self.layout == LayoutPreset::DualColumns {
            let width = self.panes_width_hint() - reserve - gap;
            let col = (width - gap) * clamp_ratio(self.quad_col_ratio);
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .gap(gap)
                .child(
                    div()
                        .flex_none()
                        .w(col)
                        .h_full()
                        .child(self.render_quadrant(0, window, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.render_quadrant(1, window, cx)),
                )
                .child(self.render_quad_col_gutter(col, window, cx))
                .into_any_element()
        } else if matches!(
            self.layout,
            LayoutPreset::QuadColumns | LayoutPreset::TripleColumns
        ) {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .gap(gap)
                .children((0..self.pane_count()).map(|quadrant| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(self.render_quadrant(quadrant, window, cx))
                        .into_any_element()
                }))
                .into_any_element()
        } else if matches!(
            self.layout,
            LayoutPreset::TripleLeft | LayoutPreset::TripleRight
        ) {
            // 1+2 / 2+1: a tall pane beside a stacked pair, sharing the quad
            // divider ratios (draggable, double-click resets).
            let width = self.panes_width_hint() - reserve - gap;
            let height = window.viewport_size().height - Self::top_rows_height(cx) - gap;
            let col = (width - gap) * clamp_ratio(self.quad_col_ratio);
            let row = (height - gap) * clamp_ratio(self.quad_row_ratio);
            let stacked =
                |top: usize, bottom: usize, window: &mut Window, cx: &mut Context<Self>| {
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(
                            div()
                                .flex_none()
                                .h(row)
                                .child(self.render_quadrant(top, window, cx)),
                        )
                        .child(self.render_quad_row_gutter(window, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .child(self.render_quadrant(bottom, window, cx)),
                        )
                        .into_any_element()
                };
            let tall = |quadrant: usize, window: &mut Window, cx: &mut Context<Self>| {
                div()
                    .flex_none()
                    .w(col)
                    .h_full()
                    .child(self.render_quadrant(quadrant, window, cx))
                    .into_any_element()
            };
            let (left, right) = if self.layout == LayoutPreset::TripleLeft {
                (tall(0, window, cx), stacked(1, 2, window, cx))
            } else {
                // The stacked pair takes the fixed column width; the tall pane flexes.
                let left = div()
                    .flex_none()
                    .w(col)
                    .h_full()
                    .child(stacked(0, 1, window, cx))
                    .into_any_element();
                let right = div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.render_quadrant(2, window, cx))
                    .into_any_element();
                (left, right)
            };
            div()
                .relative()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .gap(gap)
                .child(left)
                .child(right)
                .child(self.render_quad_col_gutter(col, window, cx))
                .into_any_element()
        } else {
            let width = self.panes_width_hint() - reserve - gap;
            let height = window.viewport_size().height - Self::top_rows_height(cx) - gap;
            let col = (width - gap) * clamp_ratio(self.quad_col_ratio);
            let row = (height - gap) * clamp_ratio(self.quad_row_ratio);
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .h(row)
                        .gap(gap)
                        .child(
                            div()
                                .flex_none()
                                .w(col)
                                .h_full()
                                .child(self.render_quadrant(0, window, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .child(self.render_quadrant(1, window, cx)),
                        ),
                )
                .child(self.render_quad_row_gutter(window, cx))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .gap(gap)
                        .child(
                            div()
                                .flex_none()
                                .w(col)
                                .h_full()
                                .child(self.render_quadrant(2, window, cx)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .child(self.render_quadrant(3, window, cx)),
                        ),
                )
                .child(self.render_quad_col_gutter(col, window, cx))
                .into_any_element()
        };
        let shared = self.shared_preview.and_then(|shared| {
            let host = self.active_view().clone();
            let covered = self.page_icon(host.entity_id()).is_some();
            let preview = host.update(cx, |e, cx| e.render_shared_preview(covered, window, cx))?;
            Some(div().flex_none().w(shared.width).h_full().child(preview))
        });
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .pr(gap)
            .pb(gap)
            .gap(gap)
            .child(grid)
            .children(shared)
            .into_any_element()
    }

    /// The 2×2 grid's vertical divider, over the gap between the columns.
    fn render_quad_col_gutter(
        &self,
        col: gpui::Pixels,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let gap = theme::paper_gap();
        let hit = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(col + gap / 2. - theme::s_6())
            .w(theme::s_12())
            .flex()
            .items_center()
            .justify_center();
        let pill = div()
            .w(crate::theme::scaled_px(3.))
            .h(theme::s_32() + theme::s_8())
            .rounded(theme::R_FULL)
            .bg(theme::line_strong());
        Splitter::new("quad-col-gutter", gpui::CursorStyle::ResizeColumn)
            .round(true)
            .dragging(self.dividers.quad_col)
            .on_start(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.dividers.quad_col = true;
                cx.notify();
            }))
            .on_double_click(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.quad_col_ratio = 0.5;
                cx.notify();
            }))
            .on_drag(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                let reserve = this
                    .shared_preview
                    .map_or(gpui::px(0.), crate::explorer::SharedPreview::reserve);
                let width = window.viewport_size().width
                    - theme::sidebar_width()
                    - reserve
                    - theme::paper_gap();
                let ratio = (e.position.x - theme::sidebar_width()) / width;
                this.quad_col_ratio = clamp_ratio(ratio);
                cx.notify();
            }))
            .on_end(cx.listener(|this, _: &DragEnd, _, cx| {
                if std::mem::take(&mut this.dividers.quad_col) {
                    cx.notify();
                }
            }))
            .render(hit, pill)
            .into_any_element()
    }

    /// The 2×2 grid's horizontal divider, in the gap between the rows.
    fn render_quad_row_gutter(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let gap = theme::paper_gap();
        let hit = div()
            .relative()
            .h(gap)
            .w_full()
            .flex()
            .items_center()
            .justify_center();
        let pill = div()
            .h(crate::theme::scaled_px(3.))
            .w(theme::s_32() + theme::s_8())
            .rounded(theme::R_FULL)
            .bg(theme::line_strong());
        Splitter::new("quad-row-gutter", gpui::CursorStyle::ResizeRow)
            .round(true)
            .dragging(self.dividers.quad_row)
            .on_start(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.dividers.quad_row = true;
                cx.notify();
            }))
            .on_double_click(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.quad_row_ratio = 0.5;
                cx.notify();
            }))
            .on_drag(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                let top = Self::top_rows_height(cx);
                let height = window.viewport_size().height - top - theme::paper_gap();
                let ratio = (e.position.y - top) / height;
                this.quad_row_ratio = clamp_ratio(ratio);
                cx.notify();
            }))
            .on_end(cx.listener(|this, _: &DragEnd, _, cx| {
                if std::mem::take(&mut this.dividers.quad_row) {
                    cx.notify();
                }
            }))
            .render(hit, pill)
            .into_any_element()
    }

    /// One quadrant: its tab strip over its active tab (Home drawn in place), outlined
    /// while it has the keyboard. Dropping a tab here moves it into this quadrant.
    fn render_quadrant(
        &self,
        quadrant: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_quadrant = quadrant == self.quad_active_quadrant;
        let pane_color = self.pane_color(quadrant);
        let content = match self.quadrant_active_ix(quadrant) {
            Some(ix) => self
                .render_home_in_tab(ix, window, cx)
                .unwrap_or_else(|| self.tabs[ix].view().clone().into_any_element()),
            None => div().into_any_element(),
        };
        div()
            .id(("quadrant", quadrant))
            .debug_selector(move || format!("quadrant-{quadrant}"))
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .rounded(theme::r_paper())
            .overflow_hidden()
            .when_some(pane_color, |d, color| d.bg(color.body_bg()))
            .when(active_quadrant, |d| {
                d.border_2().border_color(theme::signal_line())
            })
            .when(!active_quadrant, |d| {
                d.border_1()
                    .border_color(pane_color.map_or_else(theme::line, |c| {
                        arke_ui::theme::pane_border_inactive(c.main())
                    }))
            })
            .capture_any_mouse_down(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                if this.quad_active_quadrant != quadrant {
                    this.focus_quadrant(quadrant, window, cx);
                }
            }))
            .drag_over::<DraggedTab>(|style, _, _, _| style.border_color(theme::signal()))
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                // On the pane body: appends, unless the insertion line is in
                // this pane's strip (drop handlers run outside-in, so this may
                // be the one that lands a strip drop).
                let Some(from) = this.tab_drag.tab.take() else {
                    return;
                };
                let _ = dragged;
                let before = match this.tab_drag.quadrant_drop.take() {
                    Some((q, before)) if q == quadrant => before,
                    _ => None,
                };
                this.tab_drag.tabs_origin = None;
                if let Some(tab) = this.tabs.get(from) {
                    this.tab_drag
                        .tabs
                        .settle(tab.id, window.mouse_position(), 1.);
                }
                this.move_tab_to_quadrant_at(from, quadrant, before, window, cx);
            }))
            .child(self.render_quadrant_strip(quadrant, window, cx))
            .child(div().flex_1().min_h_0().min_w_0().child(content))
            .into_any_element()
    }

    /// A quadrant's own tab strip: Q badge, its tabs (title, pin mark, close), and the
    /// new-tab button. Tabs drag to reorder here or into another quadrant (or onto
    /// the sidebar list as usual), with an insertion line where they would land.
    #[expect(
        clippy::too_many_lines,
        reason = "badge, rename box, tabs and drop line"
    )]
    fn render_quadrant_strip(
        &self,
        quadrant: usize,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_ix = self.quadrant_active_ix(quadrant);
        // The insertion line where a dragged tab would land in this strip.
        let drop_before = match self.tab_drag.quadrant_drop {
            Some((q, before)) if q == quadrant => Some(before),
            _ => None,
        };
        let indicator = || {
            div()
                .debug_selector(|| "quadrant-drop-indicator".to_owned())
                .flex_none()
                .w(crate::theme::scaled_px(3.))
                .h(theme::h_ctl_sm())
                .rounded(theme::R_FULL)
                .bg(theme::signal())
                .into_any_element()
        };
        let mut tabs: Vec<AnyElement> = Vec::new();
        for ix in self.quadrant_tabs(quadrant) {
            if drop_before == Some(Some(self.tabs[ix].id)) {
                tabs.push(indicator());
            }
            tabs.push(self.render_quadrant_tab(quadrant, ix, Some(ix) == active_ix, cx));
        }
        if drop_before == Some(None) {
            tabs.push(indicator());
        }
        let strip_color = self.pane_color(quadrant);
        div()
            .id(("quadrant-strip", quadrant))
            .when_some(strip_color, |d, color| d.bg(color.strip_bg()))
            .debug_selector(move || format!("quadrant-strip-{quadrant}"))
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_2())
            .px(theme::s_4())
            .py(theme::s_2())
            .overflow_x_hidden()
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                // The strip's empty space: appends (a tab's own drop stops here).
                cx.stop_propagation();
                this.drop_tab_on_quadrant_strip(quadrant, dragged, window, cx);
            }))
            .children(
                self.pane_rename
                    .as_ref()
                    .filter(|r| r.quadrant == quadrant)
                    .map(|r| {
                        div()
                            .flex_none()
                            .w(crate::theme::scaled_px(110.))
                            .child(crate::place_names::rename_box(r.input.clone()))
                            .into_any_element()
                    }),
            )
            .when(
                self.pane_rename
                    .as_ref()
                    .is_none_or(|r| r.quadrant != quadrant),
                |d| {
                    d.child(
                        div()
                            .id(("pane-badge", quadrant))
                            .flex_none()
                            .px(theme::s_4())
                            .rounded(theme::r_4())
                            .text_size(theme::fs_11())
                            .font_weight(theme::FW_STRONG)
                            .when(quadrant == self.quad_active_quadrant, |d| {
                                d.bg(theme::signal()).text_color(theme::on_signal())
                            })
                            .when(quadrant != self.quad_active_quadrant, |d| {
                                d.text_color(if strip_color.is_some() {
                                    theme::text_muted()
                                } else {
                                    theme::text_subtle()
                                })
                            })
                            .child(self.pane_label(quadrant))
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    let items = Self::pane_menu_rows(quadrant);
                                    this.open_sidebar_menu(e.position, items, cx);
                                }),
                            )
                            .on_click(cx.listener(
                                move |this, e: &gpui::ClickEvent, window, cx| {
                                    if e.click_count() >= 2 {
                                        cx.stop_propagation();
                                        this.start_pane_rename(quadrant, window, cx);
                                    }
                                },
                            )),
                    )
                },
            )
            .children(tabs)
            .child(
                IconButton::new(
                    ("quadrant-new-tab", quadrant),
                    Icon::Plus,
                    t!("sidebar.new_tab").into_owned(),
                )
                .size(IconButtonSize::Compact)
                .icon_color(theme::text_subtle())
                .tooltip(crate::workspace::tooltip(t!("sidebar.new_tab").to_string()))
                .on_click(cx.listener(
                    move |this, _: &gpui::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        this.new_tab_in_quadrant(quadrant, window, cx);
                    },
                )),
            )
            .into_any_element()
    }

    /// One tab on a quadrant's strip.
    #[expect(
        clippy::too_many_lines,
        reason = "one tab's look, drag and menu together"
    )]
    fn render_quadrant_tab(
        &self,
        quadrant: usize,
        ix: usize,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab = &self.tabs[ix];
        let title = self.page_title(tab.view().entity_id()).map_or_else(
            || tab.view().read(cx).tab_title(),
            |(title, _)| title.into(),
        );
        let dragged = DraggedTab {
            ix,
            title: title.clone(),
            page: self
                .page_title(tab.view().entity_id())
                .map(|(_, icon)| icon),
            root: {
                let view = tab.view().read(cx);
                let known = crate::known_places::KnownMap::of(&view.places);
                view.display_path()
                    .and_then(|path| sidebar::Root::of(path, &view.places, &known))
            },
        };
        let tab_id = tab.id;
        let close = (!tab.pinned).then(|| {
            IconButton::new(
                ("quadrant-tab-close", tab.id),
                Icon::Close,
                t!("sidebar.close_tab").into_owned(),
            )
            .size(IconButtonSize::Small)
            .icon_color(theme::text_subtle())
            .tooltip(crate::workspace::tooltip(
                t!("sidebar.close_tab").to_string(),
            ))
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                cx.stop_propagation();
                this.tab_drag.clicked = None;
                this.close_tab_with_mouse(ix, window, cx);
            }))
        });
        div()
            .id(gpui::ElementId::from(("quadrant-tab", tab.id)))
            .debug_selector(move || format!("quadrant-tab-{ix}"))
            .flex()
            .items_center()
            .gap(theme::s_4())
            .min_w_0()
            .max_w(crate::theme::scaled_px(180.))
            .h(theme::h_ctl_sm())
            .pl(theme::s_8())
            .pr(theme::s_2())
            .rounded(theme::r_4())
            .text_size(theme::fs_13())
            .cursor_pointer()
            .when(self.tab_drag.tabs.is_lifted(&tab_id), |d| d.opacity(0.4))
            .when(active, |d| {
                d.bg(theme::signal_wash())
                    .text_color(theme::text())
                    .font_weight(theme::FW_STRONG)
            })
            .when(!active, |d| d.text_color(theme::text_muted()))
            .hover(|d| d.bg(theme::wash()))
            .children(tab.color.map(|color| {
                div()
                    .flex_none()
                    .size(theme::s_8())
                    .rounded(theme::R_FULL)
                    .bg(color.rgba())
                    .into_any_element()
            }))
            .child(sidebar::folder_or_root(dragged.root.as_ref()))
            .when(tab.pinned, |d| {
                d.child(
                    gpui::svg()
                        .path(Icon::Pin.path())
                        .size(theme::icon_sm())
                        .flex_none()
                        .text_color(theme::text_subtle()),
                )
            })
            .child(div().min_w_0().truncate().child(title))
            .children(close)
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    if !this.tabs.get(ix).is_some_and(|tab| tab.pinned) {
                        this.close_tab_with_mouse(ix, window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let items = this.tab_menu(ix, cx);
                    this.open_sidebar_menu(e.position, items, cx);
                }),
            )
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                this.tab_clicked(ix, None, e.click_count(), window, cx);
            }))
            .on_drag_move(
                cx.listener(move |this, e: &DragMoveEvent<DraggedTab>, _, cx| {
                    this.on_quadrant_tab_drag_move(quadrant, tab_id, e, cx);
                }),
            )
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, window, cx| {
                cx.stop_propagation();
                this.drop_tab_on_quadrant_strip(quadrant, dragged, window, cx);
            }))
            .on_drag(dragged, {
                let workspace = cx.entity().downgrade();
                move |dragged, grab, _, cx| {
                    // Like the sidebar's tabs: record the order for Esc and lift the
                    // tab, so the drag state the strips and sidebar read is set.
                    // (This was missing, so pane tabs could not be dragged at all.)
                    let _ = workspace.update(cx, |ws, cx| {
                        ws.note_tabs_origin();
                        ws.tab_drag.tab = Some(dragged.ix);
                        ws.tab_drag.quadrant_drop = None;
                        if let Some(tab) = ws.tabs.get(dragged.ix) {
                            ws.tab_drag.tabs.lift(tab.id, grab);
                        }
                        cx.notify();
                    });
                    cx.new(|_| dragged.clone())
                }
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_ratio, quadrant_span, stepped_quadrant};
    use crate::settings::LayoutPreset;

    #[test]
    fn quadrants_step_around() {
        assert_eq!(stepped_quadrant(0, 1, 4), 1);
        assert_eq!(stepped_quadrant(3, 1, 4), 0);
        assert_eq!(stepped_quadrant(0, -1, 4), 3);
        assert_eq!(stepped_quadrant(2, -1, 4), 1);
        // Three-pane layouts wrap among the three shown panes.
        assert_eq!(stepped_quadrant(2, 1, 3), 0);
        assert_eq!(stepped_quadrant(0, -1, 3), 2);
    }

    #[test]
    fn spans_cover_each_group_and_the_gap_for_a_missing_one() {
        let quadrants = [0, 0, 1, 3, 3, 3];
        assert_eq!(quadrant_span(&quadrants, 0), (0, 2));
        assert_eq!(quadrant_span(&quadrants, 1), (2, 3));
        // Quadrant 2 has no tab: its group would go between 1 and 3.
        assert_eq!(quadrant_span(&quadrants, 2), (3, 3));
        assert_eq!(quadrant_span(&quadrants, 3), (3, 6));
        assert_eq!(quadrant_span(&[], 0), (0, 0));
    }

    #[test]
    fn ratios_stay_usable() {
        assert_eq!(clamp_ratio(0.5), 0.5);
        assert_eq!(clamp_ratio(0.0), 0.15);
        assert_eq!(clamp_ratio(1.0), 0.85);
        assert_eq!(clamp_ratio(f32::NAN), 0.5);
        assert_eq!(clamp_ratio(f32::INFINITY), 0.5);
    }

    #[test]
    fn layouts_cycle_through_the_presets() {
        assert_eq!(
            LayoutPreset::ClassicSingle.next(),
            LayoutPreset::DualColumns
        );
        assert_eq!(LayoutPreset::DualColumns.next(), LayoutPreset::TripleLeft);
        assert_eq!(LayoutPreset::ClassicDual.next(), LayoutPreset::TripleLeft);
        assert_eq!(LayoutPreset::TripleLeft.next(), LayoutPreset::TripleRight);
        assert_eq!(
            LayoutPreset::TripleRight.next(),
            LayoutPreset::TripleColumns
        );
        assert_eq!(LayoutPreset::TripleColumns.next(), LayoutPreset::QuadGrid);
        assert_eq!(LayoutPreset::QuadGrid.next(), LayoutPreset::QuadColumns);
        assert_eq!(
            LayoutPreset::QuadColumns.next(),
            LayoutPreset::ClassicSingle
        );
        assert!(LayoutPreset::DualColumns.is_quad());
        assert_eq!(LayoutPreset::DualColumns.pane_count(), 2);
        assert!(LayoutPreset::TripleLeft.is_quad());
        assert_eq!(LayoutPreset::TripleColumns.pane_count(), 3);
        assert!(LayoutPreset::QuadGrid.is_quad());
        assert!(LayoutPreset::QuadColumns.is_quad());
        assert!(!LayoutPreset::ClassicDual.is_quad());
    }
}
