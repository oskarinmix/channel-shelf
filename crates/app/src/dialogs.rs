//! Every dialog. Each function opens one and returns immediately.

mod add_channels;
mod files;
mod manage;
mod player;
mod settings;
mod tags;

use crate::{
    i18n::Lang,
    state::{AppState, StateEvent},
};
use channel_shelf_core::{
    Channel, Result, Store, TagTarget, Video, http::Client, share::ExportScope,
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogFooter, DialogId},
};
use gpui_kit::{prelude::FluentBuilder as _, *};

type State = Entity<AppState>;

/// `list` is preselected when given.
pub fn add_channels(state: &State, list: Option<i64>, window: &mut Window, cx: &mut App) {
    add_channels::open(state, list, window, cx);
}
/// `category` is preselected when given; a new category can be typed.
pub fn new_list(state: &State, category: Option<i64>, window: &mut Window, cx: &mut App) {
    manage::new_list(state, category, window, cx);
}
pub fn rename_category(state: &State, id: i64, name: &str, window: &mut Window, cx: &mut App) {
    manage::rename(state, manage::Target::Category(id), name, window, cx);
}
pub fn rename_list(state: &State, id: i64, name: &str, window: &mut Window, cx: &mut App) {
    manage::rename(state, manage::Target::List(id), name, window, cx);
}
pub fn delete_category(state: &State, id: i64, name: &str, window: &mut Window, cx: &mut App) {
    manage::delete(state, manage::Target::Category(id), name, window, cx);
}
pub fn delete_list(state: &State, id: i64, name: &str, window: &mut Window, cx: &mut App) {
    manage::delete(state, manage::Target::List(id), name, window, cx);
}
/// Checkboxes for the lists a channel belongs to.
pub fn edit_channel_lists(state: &State, channel: &Channel, window: &mut Window, cx: &mut App) {
    manage::edit_channel_lists(state, channel, window, cx);
}
/// The tags of a channel or a video. `title` names it; `current` are its tags now.
pub fn edit_tags(
    state: &State,
    target: TagTarget,
    title: &str,
    current: &[String],
    window: &mut Window,
    cx: &mut App,
) {
    tags::edit(state, target, title, current, window, cx);
}
pub fn rename_tag(state: &State, id: i64, name: &str, window: &mut Window, cx: &mut App) {
    manage::rename(state, manage::Target::Tag(id), name, window, cx);
}
pub fn delete_tag(state: &State, id: i64, name: &str, window: &mut Window, cx: &mut App) {
    manage::delete(state, manage::Target::Tag(id), name, window, cx);
}
pub fn clear_history(state: &State, window: &mut Window, cx: &mut App) {
    manage::clear_history(state, window, cx);
}
pub fn settings(state: &State, window: &mut Window, cx: &mut App) {
    settings::open(state, window, cx);
}
/// Asks to accept the terms, then plays `video` in the app or in the browser.
pub fn terms_to_play(state: &State, video: &Video, window: &mut Window, cx: &mut App) {
    player::terms_to_play(state, video, window, cx);
}
/// Asks to accept the terms that a saved key waits for.
pub fn terms_for_key(state: &State, window: &mut Window, cx: &mut App) {
    player::terms_for_key(state, window, cx);
}
/// Asks where to save; `name` is the suggested file name without extension.
pub fn export(state: &State, scope: ExportScope, name: &str, window: &mut Window, cx: &mut App) {
    files::export(state, scope, name, window, cx);
}
/// Imports a Channel Shelf JSON file: lists or a full backup.
pub fn import(state: &State, window: &mut Window, cx: &mut App) {
    files::import(state, window, cx);
}
/// A message for any core error, in the current language.
pub fn error_text(error: &channel_shelf_core::Error, cx: &App) -> String {
    Lang::get(cx).error_message(error)
}

/// The body of a dialog; the shared shell gives it a title, a footer and Enter.
trait Modal: Render + Sized {
    fn heading(&self, lang: Lang) -> SharedString;
    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter;
    /// Enter, or the primary button.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

fn show<M: Modal>(view: Entity<M>, width: f32, window: &mut Window, cx: &mut App) -> DialogId {
    window.open_dialog(cx, move |dialog, _, cx| {
        let lang = Lang::get(cx);
        let heading = view.read(cx).heading(lang);
        let footer = view.update(cx, |view, cx| view.footer(cx));
        let submit = view.clone();
        dialog
            .title(heading)
            .w(px(width))
            // A stray click must not throw away what was typed.
            .overlay_closable(false)
            .child(view.clone())
            .footer(footer)
            .on_ok(move |_, window, cx| {
                submit.update(cx, |view, cx| view.submit(window, cx));
                false
            })
    })
}

fn cancel_button(label: &'static str) -> Button {
    Button::new("cancel")
        .label(label)
        .on_click(|_, window, cx| window.close_dialog(cx))
}

/// The primary button: shows progress and cannot be pressed twice.
fn submit_button<M: Modal>(label: &'static str, busy: bool, cx: &mut Context<M>) -> Button {
    Button::new("submit")
        .primary()
        .label(label)
        .loading(busy)
        .disabled(busy)
        .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx)))
}

fn error_line(message: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().danger)
        .child(message.into())
}

fn hint(message: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(message.into())
}

/// Runs a store change off the UI thread and reloads, then hands the result to
/// `done`. The work finishes even if the dialog is closed meanwhile; an error
/// that no dialog can show goes to the window.
fn run<V: 'static, T: Send + 'static>(
    state: &State,
    work: impl FnOnce(&Store, &Client) -> Result<T> + Send + 'static,
    done: impl FnOnce(&mut V, Result<T>, &mut Window, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let work = state.read(cx).background(work);
    let state = state.clone();
    cx.spawn_in(window, async move |view, cx| {
        let result = work.await;
        state.update(cx, |state, cx| state.reload(cx));
        if let Some(view) = view.upgrade() {
            view.update_in(cx, |view, window, cx| done(view, result, window, cx))
                .ok();
        } else if let Err(error) = result {
            state.update(cx, |_, cx| cx.emit(StateEvent::Failed(error)));
        }
    })
    .detach();
}
