// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! "Who has this file open" (Arke-Q, Stillfeather-style): when a delete, move or rename
//! fails because items are in use and the Restart Manager lookup named the programs
//! holding them (`windows/inuse.rs`, filled into `ItemFailure::holders` by the platform),
//! this dialog names them instead of only toasting "open in another program".
//!
//! One program: Switch to it, or Try again. Several: tick the ones to close (asked with
//! `WM_CLOSE`, never terminated, so unsaved work is asked about), Skip the held items and
//! continue with the rest, Retry, or Cancel. Closing then retries the failed items; if a
//! program is still holding them the dialog comes back with whoever is left.

use std::path::PathBuf;

use gpui::{ClickEvent, Context, FocusHandle, KeyBinding, Window, actions, div, prelude::*};
use rust_i18n::t;

use super::Explorer;
use crate::components::{Button, Checkbox, Dialog, DialogButtons, DialogWidth};
use crate::shell::{FileOp, ItemFailure, ShellError};
use crate::theme;

actions!(inuse_dialog, [InUseCancel]);

const CONTEXT: &str = "InUseDialog";

pub(crate) fn bind_keys(cx: &mut gpui::App) {
    cx.bind_keys([KeyBinding::new("escape", InUseCancel, Some(CONTEXT))]);
}

/// One program holding some of the failed items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HolderRow {
    pub(crate) app: String,
    pub(crate) pid: u32,
    /// How many failed items it holds.
    pub(crate) items: usize,
    pub(crate) checked: bool,
}

/// The failed items that are in use, their holders grouped by process, and what to run
/// again: `retry` is every failed item, `skip` is the failed items nobody named holds
/// (continuing without the held ones).
pub(crate) struct InUseDialog {
    verb: &'static str,
    pub(crate) files: Vec<String>,
    pub(crate) holders: Vec<HolderRow>,
    pub(crate) retry: Option<FileOp>,
    skip: Option<FileOp>,
    focus: FocusHandle,
    focused: bool,
}

/// Groups the holders of `failed` by process, most items first. Pure, for tests.
pub(crate) fn group_holders(failed: &[ItemFailure]) -> Vec<HolderRow> {
    let mut rows: Vec<HolderRow> = Vec::new();
    for failure in failed {
        for holder in &failure.holders {
            match rows.iter_mut().find(|row| row.pid == holder.pid) {
                Some(row) => row.items += 1,
                None => rows.push(HolderRow {
                    app: if holder.app.is_empty() {
                        t!("inuse.unknown_app").into_owned()
                    } else {
                        holder.app.clone()
                    },
                    pid: holder.pid,
                    items: 1,
                    checked: true,
                }),
            }
        }
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.items));
    rows
}

/// The retry operation without the items in `held` (Skip): `None` when nothing is left.
pub(crate) fn without_held(retry: &FileOp, held: &[PathBuf]) -> Option<FileOp> {
    match retry {
        FileOp::Delete { paths, recycle } => {
            let paths: Vec<_> = paths
                .iter()
                .filter(|path| !held.contains(path))
                .cloned()
                .collect();
            (!paths.is_empty()).then_some(FileOp::Delete {
                paths,
                recycle: *recycle,
            })
        }
        FileOp::Move { sources, dest } => {
            let sources: Vec<_> = sources
                .iter()
                .filter(|path| !held.contains(path))
                .cloned()
                .collect();
            (!sources.is_empty()).then_some(FileOp::Move {
                sources,
                dest: dest.clone(),
            })
        }
        FileOp::RenameMany { items } => {
            let items: Vec<_> = items
                .iter()
                .filter(|(path, _)| !held.contains(path))
                .cloned()
                .collect();
            (!items.is_empty()).then_some(FileOp::RenameMany { items })
        }
        _ => None,
    }
}

impl Explorer {
    /// Opens the dialog when `error` has in-use failures with named holders and the
    /// operation can be retried; returns whether it opened (the toast is then skipped).
    pub(crate) fn maybe_open_inuse(
        &mut self,
        verb: &'static str,
        error: &ShellError,
        retry: Option<FileOp>,
        cx: &mut Context<Self>,
    ) -> bool {
        let ShellError::Items { failed } = error else {
            return false;
        };
        let holders = group_holders(failed);
        if holders.is_empty() || retry.is_none() {
            return false;
        }
        let held: Vec<PathBuf> = failed
            .iter()
            .filter(|failure| !failure.holders.is_empty())
            .map(|failure| failure.path.clone())
            .collect();
        let files: Vec<String> = failed
            .iter()
            .filter(|failure| !failure.holders.is_empty())
            .map(|failure| {
                failure.path.file_name().map_or_else(
                    || failure.path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                )
            })
            .collect();
        let skip = retry.as_ref().and_then(|retry| without_held(retry, &held));
        self.inuse_dialog = Some(InUseDialog {
            verb,
            files,
            holders,
            retry,
            skip,
            focus: cx.focus_handle(),
            focused: false,
        });
        cx.notify();
        true
    }

    fn close_inuse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inuse_dialog.take().is_some() {
            window.focus(&self.list_focus, cx);
            cx.notify();
        }
    }

    /// Retry / Skip / Close-selected-then-retry, per `which`.
    pub(crate) fn inuse_act(
        &mut self,
        which: InUseAct,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self.inuse_dialog.take() else {
            return;
        };
        window.focus(&self.list_focus, cx);
        match which {
            InUseAct::Cancel => cx.notify(),
            InUseAct::Switch => {
                if let Some(holder) = dialog.holders.first() {
                    crate::platform::sys::switch_to_process(holder.pid);
                }
                // Stay open: the user closes the file there, then Try again here.
                self.inuse_dialog = Some(dialog);
                cx.notify();
            }
            InUseAct::Retry => {
                if let Some(op) = dialog.retry {
                    self.retry_op(op, cx);
                }
            }
            InUseAct::Skip => {
                if let Some(op) = dialog.skip {
                    self.retry_op(op, cx);
                } else {
                    cx.notify();
                }
            }
            InUseAct::CloseChecked => {
                let pids: Vec<u32> = dialog
                    .holders
                    .iter()
                    .filter(|holder| holder.checked)
                    .map(|holder| holder.pid)
                    .collect();
                crate::platform::sys::close_processes(&pids);
                if let Some(op) = dialog.retry {
                    self.retry_op(op, cx);
                }
            }
        }
    }

    pub(crate) fn render_inuse(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if let Some(dialog) = self.inuse_dialog.as_mut()
            && !dialog.focused
        {
            dialog.focused = true;
            let focus = dialog.focus.clone();
            window.focus(&focus, cx);
        }
        let dialog = self.inuse_dialog.as_ref()?;
        let single = dialog.holders.len() == 1;
        let title = t!("inuse.title", op = t!(dialog.verb)).into_owned();
        let intro = if single {
            t!(
                "inuse.intro_one",
                app = dialog.holders[0].app,
                files = dialog.files.join(", ")
            )
            .into_owned()
        } else {
            t!(
                "inuse.intro_many",
                count = dialog.holders.len(),
                files = dialog.files.join(", ")
            )
            .into_owned()
        };
        let rows: Vec<gpui::AnyElement> = dialog
            .holders
            .iter()
            .enumerate()
            .map(|(ix, holder)| {
                let label = t!(
                    "inuse.holder",
                    app = holder.app,
                    pid = holder.pid,
                    count = holder.items
                )
                .into_owned();
                if single {
                    div().child(label).into_any_element()
                } else {
                    Checkbox::new(
                        gpui::SharedString::from(format!("inuse-holder-{ix}")),
                        label,
                        holder.checked,
                    )
                    .key_stop()
                    .on_toggle({
                        let this = cx.entity();
                        move |want, _, cx| {
                            this.update(cx, |this, cx| {
                                if let Some(dialog) = this.inuse_dialog.as_mut()
                                    && let Some(row) = dialog.holders.get_mut(ix)
                                {
                                    row.checked = want;
                                    cx.notify();
                                }
                            });
                        }
                    })
                    .into_any_element()
                }
            })
            .collect();
        let focus = dialog.focus.clone();
        let buttons = Self::inuse_buttons(single, dialog.skip.is_some(), cx);
        Some(
            Dialog::new("inuse", title)
                .width(DialogWidth::Form)
                .key_context(CONTEXT)
                .focus_scope(&focus)
                .on_action(cx.listener(|this, _: &InUseCancel, window, cx| {
                    this.close_inuse(window, cx);
                }))
                .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                    this.close_inuse(window, cx);
                }))
                .child(div().text_color(theme::text_muted()).child(intro))
                .child(div().flex().flex_col().gap(theme::s_8()).children(rows))
                .buttons(buttons)
                .into_any_element(),
        )
    }

    fn inuse_buttons(single: bool, can_skip: bool, cx: &mut Context<Self>) -> DialogButtons {
        let mut buttons = DialogButtons::new(
            Button::new("inuse-cancel", t!("confirm.cancel").into_owned()).on_click(cx.listener(
                |this, _: &ClickEvent, window, cx| {
                    this.inuse_act(InUseAct::Cancel, window, cx);
                },
            )),
            Button::new("inuse-retry", t!("inuse.retry").into_owned()).on_click(cx.listener(
                |this, _: &ClickEvent, window, cx| {
                    this.inuse_act(InUseAct::Retry, window, cx);
                },
            )),
        );
        if single {
            buttons = buttons.between(
                Button::new("inuse-switch", t!("inuse.switch").into_owned()).on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        this.inuse_act(InUseAct::Switch, window, cx);
                    },
                )),
            );
        } else {
            buttons = buttons.between(
                Button::new("inuse-close", t!("inuse.close_checked").into_owned()).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.inuse_act(InUseAct::CloseChecked, window, cx);
                    }),
                ),
            );
            if can_skip {
                buttons = buttons.child(
                    Button::new("inuse-skip", t!("inuse.skip").into_owned()).on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.inuse_act(InUseAct::Skip, window, cx);
                        },
                    )),
                );
            }
        }
        buttons
    }
}

#[derive(Clone, Copy)]
pub(crate) enum InUseAct {
    Cancel,
    Switch,
    Retry,
    Skip,
    CloseChecked,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Holder;

    fn failure(path: &str, holders: &[(&str, u32)]) -> ItemFailure {
        let mut failure = ItemFailure::new(
            PathBuf::from(path),
            arke_core::failure::FailReason::InUse,
            String::new(),
        );
        failure.holders = holders
            .iter()
            .map(|(app, pid)| Holder {
                app: (*app).to_owned(),
                pid: *pid,
            })
            .collect();
        failure
    }

    #[test]
    fn holders_group_by_process() {
        let failed = [
            failure("a.docx", &[("Word", 10), ("Chrome", 20)]),
            failure("b.docx", &[("Word", 10)]),
            failure("c.txt", &[]),
        ];
        let rows = group_holders(&failed);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].app.as_str(), rows[0].items), ("Word", 2));
        assert_eq!((rows[1].app.as_str(), rows[1].items), ("Chrome", 1));
        assert!(rows.iter().all(|row| row.checked));
    }

    #[test]
    fn skip_drops_held_items_only() {
        let retry = FileOp::Delete {
            paths: vec![PathBuf::from("a"), PathBuf::from("b")],
            recycle: true,
        };
        assert_eq!(
            without_held(&retry, &[PathBuf::from("a")]),
            Some(FileOp::Delete {
                paths: vec![PathBuf::from("b")],
                recycle: true,
            })
        );
        assert_eq!(
            without_held(&retry, &[PathBuf::from("a"), PathBuf::from("b")]),
            None
        );
    }
}
