//! Moving and copying channels between lists, by dragging, keys and menus.

use crate::{i18n::Lang, shell::Shell};
use channel_shelf_core::{Category, Error, Result, store::Transfer};
use gpui_kit::{
    base::AutoScroll,
    component::{ActiveTheme, WindowExt, notification::Notification},
    *,
};
use std::collections::HashMap;

actions!(channel_shelf, [CutChannel, CopyChannel, PasteChannel]);

/// Key contexts of the sidebar rows. Text fields keep these keys for themselves.
pub const LIST_CONTEXT: &str = "SidebarList";
pub const CHANNEL_CONTEXT: &str = "SidebarChannel";

pub fn bind_keys(cx: &mut App) {
    let (cut, copy, paste) = if cfg!(target_os = "macos") {
        ("cmd-x", "cmd-c", "cmd-v")
    } else {
        ("ctrl-x", "ctrl-c", "ctrl-v")
    };
    let rows = format!("{LIST_CONTEXT} || {CHANNEL_CONTEXT}");
    cx.bind_keys([
        KeyBinding::new(cut, CutChannel, Some(CHANNEL_CONTEXT)),
        KeyBinding::new(copy, CopyChannel, Some(CHANNEL_CONTEXT)),
        KeyBinding::new(paste, PasteChannel, Some(&rows)),
    ]);
}

/// A channel as it sits in one list: what is dragged, cut or copied.
#[derive(Clone)]
pub struct ChannelRef {
    pub channel: String,
    pub title: SharedString,
    pub list: i64,
}

/// What follows the pointer during a drag.
pub struct DragPreview {
    title: SharedString,
    /// Where in the row the drag began; the preview is drawn from the row's corner.
    grab: Point<Pixels>,
}

impl DragPreview {
    pub fn new(dragged: &ChannelRef, grab: Point<Pixels>) -> Self {
        Self {
            title: dragged.title.clone(),
            grab,
        }
    }
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .pl(self.grab.x + px(12.))
            .pt(self.grab.y + px(8.))
            .font_family(theme.font_family.clone())
            .child(
                div()
                    .max_w(px(220.))
                    .truncate()
                    .px_3()
                    .py_1()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme.sidebar_primary)
                    .bg(theme.sidebar)
                    .text_color(theme.sidebar_foreground)
                    .text_sm()
                    .child(self.title.clone()),
            )
    }
}

/// Every list with its name, plus the category when the name alone is ambiguous.
pub fn list_labels(library: &[Category]) -> Vec<(i64, String)> {
    let lists = || {
        library
            .iter()
            .flat_map(|category| category.lists.iter().map(move |list| (category, list)))
    };
    let mut uses = HashMap::new();
    for (_, list) in lists() {
        *uses.entry(list.name.to_lowercase()).or_insert(0) += 1;
    }
    lists()
        .map(|(category, list)| {
            let label = if uses[&list.name.to_lowercase()] > 1 {
                format!("{} ({})", list.name, category.name)
            } else {
                list.name.clone()
            };
            (list.id, label)
        })
        .collect()
}

impl Shell {
    /// Remembers the channel. A cut moves nothing until it is pasted.
    pub(crate) fn clip_channel(
        &mut self,
        channel: ChannelRef,
        transfer: Transfer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if transfer == Transfer::Copy {
            let message = Lang::get(cx).channel_copied(&channel.title);
            window.push_notification(Notification::info(message), cx);
        }
        self.clipboard = Some((channel, transfer));
        cx.notify();
    }

    /// Returns whether there was a cut to cancel.
    pub(crate) fn cancel_cut(&mut self, cx: &mut Context<Self>) -> bool {
        let cut = matches!(self.clipboard, Some((_, Transfer::Move)));
        if cut {
            self.clipboard = None;
            cx.notify();
        }
        cut
    }

    pub(crate) fn paste_channel(&mut self, list: i64, cx: &mut Context<Self>) {
        let Some((channel, transfer)) = self.clipboard.clone() else {
            return;
        };
        if transfer == Transfer::Move {
            self.clipboard = None;
            cx.notify();
        }
        self.transfer_channel(channel, list, transfer, cx);
    }

    pub(crate) fn drop_channel(
        &mut self,
        dragged: &ChannelRef,
        list: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if dragged.list == list {
            return;
        }
        let modifiers = window.modifiers();
        let copy = if cfg!(target_os = "macos") {
            modifiers.alt
        } else {
            modifiers.control
        };
        let transfer = if copy { Transfer::Copy } else { Transfer::Move };
        self.transfer_channel(dragged.clone(), list, transfer, cx);
    }

    pub(crate) fn transfer_channel(
        &mut self,
        from: ChannelRef,
        to: i64,
        transfer: Transfer,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |state, cx| {
            // A list that is gone has no name; the store then reports it.
            let list = list_labels(&state.library)
                .into_iter()
                .find(|(id, _)| *id == to)
                .map(|(_, label)| label)
                .unwrap_or_default();
            state.transfer_channel(from, (to, list), transfer, cx);
        });
    }

    pub(crate) fn transfer_notification(
        &self,
        transfer: Transfer,
        (channel, list): (&str, &str),
        result: &Result<bool>,
        cx: &App,
    ) -> Notification {
        let lang = Lang::get(cx);
        match result {
            Ok(true) if transfer == Transfer::Move => {
                Notification::info(lang.channel_moved_to(channel, list))
            }
            Ok(true) => Notification::info(lang.channel_copied_to(channel, list)),
            Ok(false) => Notification::info(lang.channel_already_in(channel, list)),
            Err(Error::NotFound) => Notification::error(lang.channel_gone(channel)),
            Err(error) => Notification::error(lang.error_message(error)),
        }
    }

    /// Scrolls the sidebar while something is dragged near its top or bottom.
    pub(crate) fn scroll_for_drag(
        &mut self,
        event: &DragMoveEvent<ChannelRef>,
        cx: &mut Context<Self>,
    ) {
        let (at, bounds) = (event.event.position, event.bounds);
        let speed = (at.x >= bounds.left() && at.x < bounds.right())
            .then(|| AutoScroll::compute_delta(at.y, bounds))
            .flatten();
        self.drag_scroll.set(speed, cx, |speed, this, cx| {
            if !cx.has_active_drag() {
                this.drag_scroll = AutoScroll::default();
                return;
            }
            let handle = &this.sidebar_scroll;
            let offset = handle.offset();
            // Half the kit's speed, which is meant for long documents.
            let y = (offset.y - speed * 0.5).clamp(-handle.max_offset().y, px(0.));
            handle.set_offset(point(offset.x, y));
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI Kit exports a `test` attribute of its own.
    use super::{Category, list_labels};
    use channel_shelf_core::List;

    #[test]
    fn lists_sharing_a_name_are_told_apart_by_category() {
        let list = |id, name: &str| List {
            id,
            name: name.into(),
            channels: Vec::new(),
        };
        let category = |id, name: &str, lists| Category {
            id,
            name: name.into(),
            lists,
        };
        let library = [
            category(1, "Work", vec![list(1, "Rust"), list(2, "Design")]),
            category(2, "Play", vec![list(3, "rust")]),
        ];
        let labels = list_labels(&library);
        let labels: Vec<_> = labels.iter().map(|(_, label)| label.as_str()).collect();
        assert_eq!(labels, ["Rust (Work)", "Design", "rust (Play)"]);
    }
}
