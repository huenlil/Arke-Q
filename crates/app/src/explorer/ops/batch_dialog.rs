// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Advanced batch rename (Arke-Q, Stillfeather-style): several selected items, F2 or the
//! context menu's Rename opens a dialog instead of renaming at once. A base name (the cursor
//! item's, by default), find & replace on each item's own name, and numbering before or after
//! the name with its own start, zero-padding and separator, with a live old → new preview.
//! Duplicates inside the batch, names already taken in the folder, and invalid names are
//! flagged in the preview and block applying, so nothing is overwritten. Applying runs as one
//! `FileOp::RenameMany`, so Ctrl+Z undoes the whole batch.
//!
//! With the defaults (base name, numbering after, start 1, separator " (") the result is the
//! old multi-rename outcome: "name (1)", "name (2)", … Extensions are kept per item; folders
//! keep their whole name. Clearing the base name applies find & replace to each item's own
//! name instead.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    ClickEvent, Context, Entity, FocusHandle, Focusable, KeyBinding, Subscription, Window, actions,
    div, prelude::*, px,
};
use rust_i18n::t;

use super::{Explorer, FileOp, OpFollowUp};
use crate::components::{Button, Checkbox, Dialog, DialogButtons, DialogWidth, Segmented};
use crate::net_dialog::{field, label};
use crate::text_input::{InputEvent, TextInput};
use crate::theme;

actions!(batch_rename, [BatchRenameCancel]);

const CONTEXT: &str = "BatchRenameDialog";

pub(crate) fn bind_keys(cx: &mut gpui::App) {
    cx.bind_keys([KeyBinding::new("escape", BatchRenameCancel, Some(CONTEXT))]);
}

/// Where the number goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NumberAt {
    #[default]
    After,
    Before,
}

/// The pattern the dialog applies, as plain values (the pure logic tests use this).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    /// A name for all of them; empty applies find & replace to each item's own name.
    pub(crate) base: String,
    pub(crate) find: String,
    pub(crate) replace: String,
    pub(crate) match_case: bool,
    pub(crate) numbering: bool,
    pub(crate) at: NumberAt,
    pub(crate) start: u64,
    /// Zero-pad to this many digits (1 = no padding).
    pub(crate) digits: usize,
    /// Between the name and the number. A "(" without its ")" is closed after the number,
    /// so the default " (" gives "name (1)".
    pub(crate) separator: String,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            base: String::new(),
            find: String::new(),
            replace: String::new(),
            match_case: false,
            numbering: true,
            at: NumberAt::After,
            start: 1,
            digits: 1,
            separator: " (".to_owned(),
        }
    }
}

/// Replaces every `find` in `text`; case-insensitively unless `match_case`.
fn replace_all(text: &str, find: &str, replace: &str, match_case: bool) -> String {
    if find.is_empty() {
        return text.to_owned();
    }
    if match_case {
        return text.replace(find, replace);
    }
    let hay: Vec<char> = text.chars().collect();
    let needle: Vec<char> = find.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < hay.len() {
        if i + needle.len() <= hay.len()
            && hay[i..i + needle.len()]
                .iter()
                .zip(&needle)
                .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
        {
            out.push_str(replace);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

/// The new stem of the `index`-th item (0-based) whose own stem is `stem`.
pub(crate) fn apply_pattern(stem: &str, index: usize, pattern: &Pattern) -> String {
    let base = pattern.base.trim();
    let mut name = if base.is_empty() {
        replace_all(stem, &pattern.find, &pattern.replace, pattern.match_case)
    } else {
        base.to_owned()
    };
    if pattern.numbering {
        let number = pattern.start.saturating_add(index as u64);
        let digits = pattern.digits.clamp(1, 10);
        let number = format!("{number:0digits$}");
        name = match pattern.at {
            NumberAt::After => {
                let close = if pattern.separator.contains('(') && !pattern.separator.contains(')') {
                    ")"
                } else {
                    ""
                };
                format!("{name}{}{number}{close}", pattern.separator)
            }
            NumberAt::Before => format!("{number}{}{name}", pattern.separator),
        };
    }
    name.trim().to_owned()
}

/// Why a previewed name can't be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Another item of the batch gets the same name.
    Duplicate,
    /// Something already in the folder (not renamed away) has the name.
    Taken,
    /// Not a usable file name (empty, bad characters, too long, …).
    Invalid,
}

/// One item of the batch: its row name (with expanded-folder parents), stem and extension.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub(crate) row: Arc<str>,
    pub(crate) stem: String,
    /// With the dot; empty for folders and files without one.
    pub(crate) ext: String,
}

impl Item {
    fn leaf(&self) -> &str {
        arke_core::tree::leaf(&self.row)
    }
    fn parent_key(&self) -> String {
        arke_core::tree::parent(&self.row)
            .unwrap_or_default()
            .to_lowercase()
    }
}

/// One preview row: the new leaf name and what is wrong with it, if anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Planned {
    pub(crate) new_name: String,
    pub(crate) problem: Option<Problem>,
    pub(crate) changed: bool,
}

/// Plans the batch: every item's new name under `pattern`, checked against the other items
/// and against `existing` (lowercased `parent/name` keys of everything in the folders).
pub(crate) fn plan(items: &[Item], existing: &HashSet<String>, pattern: &Pattern) -> Vec<Planned> {
    let mut planned: Vec<Planned> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let stem = apply_pattern(&item.stem, index, pattern);
            let new_name = format!("{stem}{}", item.ext);
            let changed = new_name != item.leaf();
            let problem =
                if stem.is_empty() || arke_core::path::validate_file_name(&new_name).is_err() {
                    Some(Problem::Invalid)
                } else {
                    None
                };
            Planned {
                new_name,
                problem,
                changed,
            }
        })
        .collect();
    // Duplicates inside the batch (same folder, case-insensitive).
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (item, row) in items.iter().zip(&planned) {
        *counts
            .entry(format!(
                "{}/{}",
                item.parent_key(),
                row.new_name.to_lowercase()
            ))
            .or_default() += 1;
    }
    let away: HashSet<String> = items
        .iter()
        .zip(&planned)
        .filter(|(_, row)| row.changed)
        .map(|(item, _)| format!("{}/{}", item.parent_key(), item.leaf().to_lowercase()))
        .collect();
    for (item, row) in items.iter().zip(&mut planned) {
        if row.problem.is_some() {
            continue;
        }
        let key = format!("{}/{}", item.parent_key(), row.new_name.to_lowercase());
        if counts.get(&key).copied().unwrap_or_default() > 1 {
            row.problem = Some(Problem::Duplicate);
            continue;
        }
        // Taken by something that isn't this item itself (a case-only rename of itself is
        // fine) and isn't being renamed away by this batch.
        let own = format!("{}/{}", item.parent_key(), item.leaf().to_lowercase());
        let renamed_away = away.contains(&key);
        if key != own && existing.contains(&key) && !renamed_away {
            row.problem = Some(Problem::Taken);
        }
    }
    planned
}

/// Whether the plan can be applied: something changes and nothing changed is a problem.
pub(crate) fn applicable(planned: &[Planned]) -> bool {
    planned.iter().any(|row| row.changed)
        && planned
            .iter()
            .all(|row| !row.changed || row.problem.is_none())
}

/// The open dialog's state, kept on the pane it was opened from.
pub(crate) struct BatchDialog {
    dir: PathBuf,
    items: Vec<Item>,
    existing: HashSet<String>,
    base: Entity<TextInput>,
    find: Entity<TextInput>,
    replace: Entity<TextInput>,
    start: Entity<TextInput>,
    digits: Entity<TextInput>,
    separator: Entity<TextInput>,
    match_case: bool,
    numbering: bool,
    at: NumberAt,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

fn input(
    text: &str,
    window: &mut Window,
    cx: &mut Context<Explorer>,
) -> (Entity<TextInput>, Subscription) {
    let text = text.to_owned();
    let entity = cx.new(|cx| {
        let mut input = TextInput::new("", cx).key_stop();
        input.set_text(text, cx);
        input
    });
    let subscription = cx.subscribe_in(
        &entity,
        window,
        |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Confirm => this.apply_batch_rename(window, cx),
            InputEvent::Cancel => this.close_batch_rename(window, cx),
            InputEvent::Changed => cx.notify(),
        },
    );
    (entity, subscription)
}

/// The preview list rows: old name → new name, problems flagged.
fn preview_rows(dialog: &BatchDialog, planned: &[Planned]) -> Vec<gpui::AnyElement> {
    dialog
        .items
        .iter()
        .zip(planned)
        .map(|(item, row)| {
            let problem = row.problem.map(|problem| match problem {
                Problem::Duplicate => t!("batch_rename.duplicate").into_owned(),
                Problem::Taken => t!("batch_rename.taken").into_owned(),
                Problem::Invalid => t!("batch_rename.invalid").into_owned(),
            });
            div()
                .flex()
                .items_center()
                .gap(theme::s_8())
                .px(theme::s_8())
                .py(theme::s_2())
                .when(row.problem.is_some() && row.changed, |d| {
                    d.bg(theme::danger_wash(false))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::text_muted())
                        .child(item.leaf().to_owned()),
                )
                .child(div().text_color(theme::text_muted()).child("→"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(!row.changed, |d| d.text_color(theme::text_disabled()))
                        .when(row.problem.is_some() && row.changed, |d| {
                            d.text_color(theme::danger())
                        })
                        .child(row.new_name.clone()),
                )
                .children(problem.filter(|_| row.changed).map(|problem| {
                    div()
                        .text_size(theme::fs_12())
                        .text_color(theme::danger())
                        .child(problem)
                }))
                .into_any_element()
        })
        .collect()
}

/// A checkbox writing `apply` into the open dialog.
fn check(
    id: &'static str,
    label: String,
    on: bool,
    cx: &mut Context<Explorer>,
    apply: fn(&mut BatchDialog, bool),
) -> Checkbox {
    let this = cx.entity();
    Checkbox::new(id, label, on)
        .key_stop()
        .on_toggle(move |want, _, cx| {
            this.update(cx, |this, cx| {
                if let Some(dialog) = this.batch_dialog.as_mut() {
                    apply(dialog, want);
                    cx.notify();
                }
            });
        })
}

/// One side of the number-position segmented control.
fn at_segment(
    id: &'static str,
    label: String,
    at: NumberAt,
    current: NumberAt,
    cx: &mut Context<Explorer>,
) -> gpui::AnyElement {
    crate::components::segment(
        div()
            .id(id)
            .px(theme::s_12())
            .py(theme::s_4())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.set_number_at(at, cx);
            }))
            .child(label),
        at == current,
        theme::text_muted(),
    )
    .into_any_element()
}

/// A label over a text field, sharing the row's width.
fn labeled(
    text: String,
    entity: &Entity<TextInput>,
    window: &Window,
    cx: &Context<Explorer>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::s_4())
        .flex_1()
        .min_w_0()
        .child(label(text))
        .child(field(entity, window, cx))
}

/// The preview list and the summary line under it.
fn preview_box(rows: Vec<gpui::AnyElement>, summary: String, problems: usize) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::s_8())
        .child(
            div()
                .id("batch-rename-preview")
                .flex()
                .flex_col()
                .max_h(px(220.))
                .overflow_y_scroll()
                .rounded(theme::r_8())
                .border_1()
                .border_color(theme::line())
                .children(rows),
        )
        .child(
            div()
                .text_size(theme::fs_12())
                .when(problems > 0, |d| d.text_color(theme::danger()))
                .when(problems == 0, |d| d.text_color(theme::text_muted()))
                .child(summary),
        )
}

impl Explorer {
    /// Opens the batch-rename dialog for `rows` (selected, display order) in `dir`.
    /// `cursor_stem` is the base name it starts with, so the defaults reproduce the old
    /// "name (1), name (2)" outcome.
    pub(crate) fn open_batch_rename(
        &mut self,
        dir: PathBuf,
        rows: Vec<Arc<str>>,
        cursor_stem: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(view), Some(model)) = (self.view(), self.model.as_ref()) else {
            return;
        };
        let entries: HashMap<&Arc<str>, &arke_core::Entry> =
            view.iter().map(|e| (&e.name, e)).collect();
        let items: Vec<Item> = rows
            .iter()
            .filter_map(|row| {
                let entry = entries.get(row)?;
                let leaf = arke_core::tree::leaf(row);
                let (stem, ext) = if entry.is_dir_like() {
                    (leaf.to_owned(), String::new())
                } else {
                    match Path::new(leaf).extension() {
                        Some(ext) => (
                            Path::new(leaf).file_stem().map_or_else(
                                || leaf.to_owned(),
                                |s| s.to_string_lossy().into_owned(),
                            ),
                            format!(".{}", ext.to_string_lossy()),
                        ),
                        None => (leaf.to_owned(), String::new()),
                    }
                };
                Some(Item {
                    row: Arc::clone(row),
                    stem,
                    ext,
                })
            })
            .collect();
        if items.len() < 2 {
            return;
        }
        // Everything in the folders, listed or filtered out, plus nested tree rows.
        let nested = view
            .iter()
            .filter(|e| arke_core::tree::parent(&e.name).is_some());
        let existing: HashSet<String> = model
            .entries
            .iter()
            .chain(nested)
            .map(|e| {
                format!(
                    "{}/{}",
                    arke_core::tree::parent(&e.name)
                        .unwrap_or_default()
                        .to_lowercase(),
                    arke_core::tree::leaf(&e.name).to_lowercase()
                )
            })
            .collect();
        let (base, s1) = input(&cursor_stem, window, cx);
        let (find, s2) = input("", window, cx);
        let (replace, s3) = input("", window, cx);
        let (start, s4) = input("1", window, cx);
        let (digits, s5) = input("1", window, cx);
        let (separator, s6) = input(" (", window, cx);
        base.update(cx, |input, cx| {
            let len = input.text().len();
            input.select_range(0..len, cx);
        });
        window.focus(&base.read(cx).focus_handle(cx), cx);
        self.batch_dialog = Some(BatchDialog {
            dir,
            items,
            existing,
            base,
            find,
            replace,
            start,
            digits,
            separator,
            match_case: false,
            numbering: true,
            at: NumberAt::After,
            focus: cx.focus_handle(),
            _subscriptions: vec![s1, s2, s3, s4, s5, s6],
        });
        cx.notify();
    }

    fn close_batch_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.batch_dialog.take().is_some() {
            window.focus(&self.list_focus, cx);
            cx.notify();
        }
    }

    fn batch_pattern(&self, cx: &Context<Self>) -> Option<Pattern> {
        let dialog = self.batch_dialog.as_ref()?;
        let text = |entity: &Entity<TextInput>| entity.read(cx).text().to_owned();
        Some(Pattern {
            base: text(&dialog.base),
            find: text(&dialog.find),
            replace: text(&dialog.replace),
            match_case: dialog.match_case,
            numbering: dialog.numbering,
            at: dialog.at,
            start: text(&dialog.start).trim().parse().unwrap_or(1),
            digits: text(&dialog.digits).trim().parse().unwrap_or(1),
            separator: text(&dialog.separator),
        })
    }

    /// Applies the dialog's plan as one RenameMany (one undo step); a plan with problems
    /// or no changes does nothing and the dialog stays open.
    fn apply_batch_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pattern) = self.batch_pattern(cx) else {
            return;
        };
        let Some(dialog) = self.batch_dialog.as_ref() else {
            return;
        };
        let planned = plan(&dialog.items, &dialog.existing, &pattern);
        if !applicable(&planned) {
            return;
        }
        let dir = dialog.dir.clone();
        let mut items = Vec::new();
        let mut select = Vec::new();
        for (item, row) in dialog.items.iter().zip(&planned) {
            select.push(arke_core::tree::join(
                arke_core::tree::parent(&item.row),
                &row.new_name,
            ));
            if row.changed {
                items.push((dir.join(&*item.row), row.new_name.clone()));
            }
        }
        self.batch_dialog = None;
        window.focus(&self.list_focus, cx);
        self.selection.select_names(select.clone());
        let follow = OpFollowUp {
            dest: Some(dir),
            select,
            ..OpFollowUp::default()
        };
        self.run_op(FileOp::RenameMany { items }, follow, cx);
    }

    /// The dialog's fields, preview and summary.
    fn batch_fields(
        dialog: &BatchDialog,
        rows: Vec<gpui::AnyElement>,
        summary: String,
        problems: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let numbering = dialog.numbering;
        let at = dialog.at;
        let match_case = dialog.match_case;
        let numbering_fields = numbering.then(|| {
            div()
                .flex()
                .gap(theme::s_12())
                .child(labeled(
                    t!("batch_rename.start").into_owned(),
                    &dialog.start,
                    window,
                    cx,
                ))
                .child(labeled(
                    t!("batch_rename.digits").into_owned(),
                    &dialog.digits,
                    window,
                    cx,
                ))
                .child(labeled(
                    t!("batch_rename.separator").into_owned(),
                    &dialog.separator,
                    window,
                    cx,
                ))
        });
        div()
            .flex()
            .flex_col()
            .gap(theme::s_12())
            .child(labeled(
                t!("batch_rename.base").into_owned(),
                &dialog.base,
                window,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .gap(theme::s_12())
                    .child(labeled(
                        t!("batch_rename.find").into_owned(),
                        &dialog.find,
                        window,
                        cx,
                    ))
                    .child(labeled(
                        t!("batch_rename.replace").into_owned(),
                        &dialog.replace,
                        window,
                        cx,
                    )),
            )
            .child(check(
                "batch-rename-match-case",
                t!("batch_rename.match_case").into_owned(),
                match_case,
                cx,
                |dialog, want| dialog.match_case = want,
            ))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(theme::s_12())
                    .child(check(
                        "batch-rename-numbering",
                        t!("batch_rename.numbering").into_owned(),
                        numbering,
                        cx,
                        |dialog, want| dialog.numbering = want,
                    ))
                    .child(
                        Segmented::new()
                            .child(at_segment(
                                "batch-rename-after",
                                t!("batch_rename.after").into_owned(),
                                NumberAt::After,
                                at,
                                cx,
                            ))
                            .child(at_segment(
                                "batch-rename-before",
                                t!("batch_rename.before").into_owned(),
                                NumberAt::Before,
                                at,
                                cx,
                            )),
                    ),
            )
            .children(numbering_fields)
            .child(preview_box(rows, summary, problems))
    }

    pub(crate) fn render_batch_rename(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let pattern = self.batch_pattern(cx)?;
        let dialog = self.batch_dialog.as_ref()?;
        let planned = plan(&dialog.items, &dialog.existing, &pattern);
        let can_apply = applicable(&planned);
        let changed = planned.iter().filter(|row| row.changed).count();
        let problems = planned
            .iter()
            .filter(|row| row.changed && row.problem.is_some())
            .count();
        let summary = if problems > 0 {
            t!("batch_rename.problems", count = problems).into_owned()
        } else {
            t!(
                "batch_rename.summary",
                changed = changed,
                total = planned.len()
            )
            .into_owned()
        };
        let rows = preview_rows(dialog, &planned);
        let focus = dialog.focus.clone();
        Some(
            Dialog::new(
                "batch-rename",
                t!("batch_rename.title", count = dialog.items.len()).into_owned(),
            )
            .width(DialogWidth::Form)
            .key_context(CONTEXT)
            .focus_scope(&focus)
            .on_action(cx.listener(|this, _: &BatchRenameCancel, window, cx| {
                this.close_batch_rename(window, cx);
            }))
            .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                this.close_batch_rename(window, cx);
            }))
            .child(Self::batch_fields(
                dialog, rows, summary, problems, window, cx,
            ))
            .buttons(DialogButtons::new(
                Button::new("batch-rename-cancel", t!("confirm.cancel").into_owned()).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.close_batch_rename(window, cx);
                    }),
                ),
                Button::new("batch-rename-ok", t!("batch_rename.apply").into_owned())
                    .disabled(!can_apply)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.apply_batch_rename(window, cx);
                    })),
            ))
            .into_any_element(),
        )
    }

    /// Number position, swapping the default separator with it (" (" after, " " before)
    /// only while it is still the default.
    fn set_number_at(&mut self, at: NumberAt, cx: &mut Context<Self>) {
        let Some(dialog) = self.batch_dialog.as_mut() else {
            return;
        };
        if dialog.at == at {
            return;
        }
        dialog.at = at;
        let separator = dialog.separator.read(cx).text().to_owned();
        let swapped = match (at, separator.as_str()) {
            (NumberAt::Before, " (") => Some(" "),
            (NumberAt::After, " ") => Some(" ("),
            _ => None,
        };
        if let Some(swapped) = swapped {
            dialog
                .separator
                .update(cx, |input, cx| input.set_text(swapped, cx));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(row: &str, stem: &str, ext: &str) -> Item {
        Item {
            row: Arc::from(row),
            stem: stem.to_owned(),
            ext: ext.to_owned(),
        }
    }

    fn existing(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| format!("/{name}")).collect()
    }

    #[test]
    fn defaults_reproduce_name_numbered() {
        let pattern = Pattern {
            base: "Holiday".to_owned(),
            ..Pattern::default()
        };
        let items = [
            item("a.jpg", "a", ".jpg"),
            item("b.png", "b", ".png"),
            item("c", "c", ""),
        ];
        let planned = plan(&items, &existing(&["a.jpg", "b.png", "c"]), &pattern);
        let names: Vec<&str> = planned.iter().map(|row| row.new_name.as_str()).collect();
        assert_eq!(names, ["Holiday (1).jpg", "Holiday (2).png", "Holiday (3)"]);
        assert!(applicable(&planned));
    }

    #[test]
    fn find_replace_keeps_each_name_and_extension() {
        let pattern = Pattern {
            find: "IMG".to_owned(),
            replace: "Trip".to_owned(),
            numbering: false,
            ..Pattern::default()
        };
        let items = [
            item("IMG_1.jpg", "IMG_1", ".jpg"),
            item("img_2.jpg", "img_2", ".jpg"),
        ];
        let planned = plan(&items, &existing(&["img_1.jpg", "img_2.jpg"]), &pattern);
        assert_eq!(planned[0].new_name, "Trip_1.jpg");
        // Case-insensitive by default.
        assert_eq!(planned[1].new_name, "Trip_2.jpg");
        let pattern = Pattern {
            match_case: true,
            ..pattern
        };
        let planned = plan(&items, &existing(&["img_1.jpg", "img_2.jpg"]), &pattern);
        assert_eq!(planned[1].new_name, "img_2.jpg");
        assert!(!planned[1].changed);
    }

    #[test]
    fn numbering_before_start_padding_separator() {
        let pattern = Pattern {
            at: NumberAt::Before,
            start: 7,
            digits: 3,
            separator: "-".to_owned(),
            ..Pattern::default()
        };
        assert_eq!(apply_pattern("photo", 0, &pattern), "007-photo");
        assert_eq!(apply_pattern("photo", 2, &pattern), "009-photo");
        let pattern = Pattern {
            start: 98,
            digits: 2,
            separator: "_".to_owned(),
            ..Pattern::default()
        };
        assert_eq!(apply_pattern("photo", 1, &pattern), "photo_99");
        // Digits are a minimum width, never a truncation.
        assert_eq!(apply_pattern("photo", 5, &pattern), "photo_103");
    }

    #[test]
    fn duplicates_and_taken_names_block_applying() {
        // No numbering and one base name: every item wants the same name.
        let pattern = Pattern {
            base: "same".to_owned(),
            numbering: false,
            ..Pattern::default()
        };
        let items = [item("a.txt", "a", ".txt"), item("b.txt", "b", ".txt")];
        let planned = plan(&items, &existing(&["a.txt", "b.txt"]), &pattern);
        assert!(
            planned
                .iter()
                .all(|row| row.problem == Some(Problem::Duplicate))
        );
        assert!(!applicable(&planned));
        // A name something else in the folder already has.
        let pattern = Pattern {
            base: "taken".to_owned(),
            numbering: false,
            ..Pattern::default()
        };
        let items = [item("a.txt", "a", ".txt"), item("b.md", "b", ".md")];
        let planned = plan(&items, &existing(&["a.txt", "b.md", "taken.txt"]), &pattern);
        assert_eq!(planned[0].problem, Some(Problem::Taken));
        assert_eq!(planned[1].problem, None);
        assert!(!applicable(&planned));
    }

    #[test]
    fn invalid_and_empty_names_are_flagged() {
        let pattern = Pattern {
            find: "a".to_owned(),
            replace: "a/b".to_owned(),
            numbering: false,
            ..Pattern::default()
        };
        let items = [item("a.txt", "a", ".txt"), item("b.txt", "b", ".txt")];
        let planned = plan(&items, &existing(&["a.txt", "b.txt"]), &pattern);
        assert_eq!(planned[0].problem, Some(Problem::Invalid));
        let pattern = Pattern {
            find: "a".to_owned(),
            numbering: false,
            ..Pattern::default()
        };
        let planned = plan(&items, &existing(&["a.txt", "b.txt"]), &pattern);
        assert_eq!(planned[0].problem, Some(Problem::Invalid));
    }

    #[test]
    fn renaming_away_frees_a_name() {
        // Swap-ish: a→b while b→c; b's old name is free because b moves away.
        let pattern = Pattern {
            find: "a".to_owned(),
            replace: "b".to_owned(),
            numbering: false,
            ..Pattern::default()
        };
        let items = [item("a.txt", "a", ".txt"), item("b.txt", "b", ".txt")];
        // b.txt is unchanged here, so a→b duplicates it…
        let planned = plan(&items, &existing(&["a.txt", "b.txt"]), &pattern);
        assert_eq!(planned[0].problem, Some(Problem::Duplicate));
        // …but with numbering both move, so neither blocks the other.
        let pattern = Pattern {
            base: "b".to_owned(),
            ..Pattern::default()
        };
        let planned = plan(&items, &existing(&["a.txt", "b.txt"]), &pattern);
        assert!(planned.iter().all(|row| row.problem.is_none()));
        assert!(applicable(&planned));
    }
}
