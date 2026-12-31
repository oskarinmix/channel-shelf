//! Creating, renaming, deleting and arranging categories and lists. Tags are
//! renamed and deleted here too.

use super::*;
use channel_shelf_core::{Category, Error, Scope};
use gpui_kit::component::{
    Selectable as _, Sizable as _,
    button::ButtonVariant,
    checkbox::Checkbox,
    form::{field, v_form},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Copy)]
pub(super) enum Target {
    Category(i64),
    List(i64),
    Tag(i64),
}

/// A text field whose error is forgotten as soon as it is edited.
pub(super) struct TextField {
    pub(super) input: Entity<InputState>,
    pub(super) error: Option<SharedString>,
    _changes: Subscription,
}

impl TextField {
    pub(super) fn new<V: 'static>(
        value: &str,
        placeholder: &'static str,
        clear: fn(&mut V),
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let value = value.to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(value)
        });
        let changes = cx.subscribe(&input, move |view, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                clear(view);
                cx.notify();
            }
        });
        Self {
            input,
            error: None,
            _changes: changes,
        }
    }

    pub(super) fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    pub(super) fn render(&self, label: &'static str) -> gpui_kit::component::form::Field {
        let field = field().label(label).child(Input::new(&self.input));
        match &self.error {
            Some(error) => field.error(error.clone()),
            None => field,
        }
    }
}

struct Rename {
    state: State,
    target: Target,
    name: TextField,
    busy: bool,
    dialog: Option<DialogId>,
}

pub(super) fn rename(state: &State, target: Target, name: &str, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| Rename {
        state: state.clone(),
        target,
        name: TextField::new(
            name,
            "",
            |view: &mut Rename| view.name.error = None,
            window,
            cx,
        ),
        busy: false,
        dialog: None,
    });
    let id = show(view.clone(), 420., window, cx);
    view.update(cx, |view, _| view.dialog = Some(id));
}

impl Modal for Rename {
    fn heading(&self, lang: Lang) -> SharedString {
        match self.target {
            Target::Category(_) => lang.rename_category_title(),
            Target::List(_) => lang.rename_list_title(),
            Target::Tag(_) => lang.rename_tag_title(),
        }
        .into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        DialogFooter::new()
            .child(cancel_button(lang.cancel()))
            .child(submit_button(lang.save(), self.busy, cx))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let name = self.name.value(cx);
        if name.is_empty() {
            self.name.error = Some(Lang::get(cx).error_message(&Error::EmptyName).into());
            cx.notify();
            return;
        }
        self.busy = true;
        cx.notify();
        let target = self.target;
        run(
            &self.state,
            move |store, _| match target {
                Target::Category(id) => store.rename_category(id, &name),
                Target::List(id) => store.rename_list(id, &name),
                Target::Tag(id) => store.rename_tag(id, &name),
            },
            move |view: &mut Rename, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(()) => {
                        if let Some(id) = view.dialog {
                            window.close_dialog_by_id(id, cx);
                        }
                    }
                    Err(error) => {
                        let lang = Lang::get(cx);
                        let message = match (&error, target) {
                            (Error::Duplicate, Target::Category(_)) => {
                                lang.duplicate_category().to_owned()
                            }
                            (Error::Duplicate, Target::List(_)) => lang.duplicate_list().to_owned(),
                            (Error::Duplicate, Target::Tag(_)) => lang.duplicate_tag().to_owned(),
                            _ => lang.error_message(&error),
                        };
                        view.name.error = Some(message.into());
                    }
                }
                cx.notify();
            },
            window,
            cx,
        );
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_form().child(self.name.render(Lang::get(cx).name()))
    }
}

struct NewList {
    state: State,
    name: TextField,
    category: TextField,
    busy: bool,
    dialog: Option<DialogId>,
}

pub(super) fn new_list(state: &State, category: Option<i64>, window: &mut Window, cx: &mut App) {
    let lang = Lang::get(cx);
    let preselected = state
        .read(cx)
        .library
        .iter()
        .find(|existing| Some(existing.id) == category)
        .map(|existing| existing.name.clone())
        .unwrap_or_default();
    let view = cx.new(|cx| NewList {
        state: state.clone(),
        // The name comes first so that typing can start at once when the
        // category is already chosen.
        name: TextField::new(
            "",
            lang.list_name_placeholder(),
            |view: &mut NewList| view.name.error = None,
            window,
            cx,
        ),
        category: TextField::new(
            &preselected,
            lang.category_placeholder(),
            |view: &mut NewList| view.category.error = None,
            window,
            cx,
        ),
        busy: false,
        dialog: None,
    });
    let id = show(view.clone(), 440., window, cx);
    view.update(cx, |view, _| view.dialog = Some(id));
}

impl Modal for NewList {
    fn heading(&self, lang: Lang) -> SharedString {
        lang.new_list_title().into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        DialogFooter::new()
            .child(cancel_button(lang.cancel()))
            .child(submit_button(lang.create(), self.busy, cx))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let lang = Lang::get(cx);
        let (name, category) = (self.name.value(cx), self.category.value(cx));
        let empty = || Some(lang.error_message(&Error::EmptyName).into());
        if name.is_empty() {
            self.name.error = empty();
        }
        if category.is_empty() {
            self.category.error = empty();
        }
        if name.is_empty() || category.is_empty() {
            cx.notify();
            return;
        }
        self.busy = true;
        cx.notify();
        run(
            &self.state,
            move |store, _| {
                let category = store.create_category(&category)?;
                store.create_list(category, &name)
            },
            |view: &mut NewList, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(_) => {
                        if let Some(id) = view.dialog {
                            window.close_dialog_by_id(id, cx);
                        }
                    }
                    Err(error) => {
                        let lang = Lang::get(cx);
                        view.name.error = Some(match error {
                            Error::Duplicate => lang.duplicate_list().into(),
                            error => lang.error_message(&error).into(),
                        });
                    }
                }
                cx.notify();
            },
            window,
            cx,
        );
    }
}

impl Render for NewList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        let typed = self.category.value(cx).to_lowercase();
        let library = self.state.read(cx).library.clone();
        let choices = library.iter().map(|category| {
            let name = category.name.clone();
            Button::new(("category", category.id as u64))
                .outline()
                .small()
                .label(category.name.clone())
                .selected(category.name.to_lowercase() == typed)
                .on_click(cx.listener(move |view, _, window, cx| {
                    let name = name.clone();
                    view.category.error = None;
                    view.category
                        .input
                        .update(cx, |input, cx| input.set_value(name, window, cx));
                    cx.notify();
                }))
        });
        let choices = h_flex().flex_wrap().gap_2().children(choices);
        v_flex()
            .gap_3()
            .child(
                v_form()
                    .child(self.name.render(lang.list_name()))
                    .child(self.category.render(lang.category())),
            )
            .when(!library.is_empty(), |this| {
                this.child(hint(lang.category_hint(), cx)).child(choices)
            })
    }
}

/// Every list as a checkbox, grouped by category.
pub(super) fn list_checkboxes<V: 'static>(
    library: &[Category],
    selected: &BTreeSet<i64>,
    toggle: fn(&mut V, i64, bool),
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let groups = library
        .iter()
        .filter(|category| !category.lists.is_empty())
        .map(|category| {
            let boxes = category.lists.iter().map(|list| {
                let id = list.id;
                Checkbox::new(("list", id as u64))
                    .label(list.name.clone())
                    .checked(selected.contains(&id))
                    .on_click(cx.listener(move |view, checked: &bool, _, cx| {
                        toggle(view, id, *checked);
                        cx.notify();
                    }))
            });
            v_flex()
                .gap_2()
                .child(hint(category.name.clone(), cx))
                .children(boxes.collect::<Vec<_>>())
        })
        .collect::<Vec<_>>();
    div()
        .id("lists")
        .max_h(px(180.))
        .overflow_y_scroll()
        .child(v_flex().gap_3().p_1().children(groups))
}

struct ChannelLists {
    state: State,
    channel: Channel,
    selected: BTreeSet<i64>,
    busy: bool,
    error: Option<SharedString>,
    dialog: Option<DialogId>,
}

pub(super) fn edit_channel_lists(
    state: &State,
    channel: &Channel,
    window: &mut Window,
    cx: &mut App,
) {
    let selected = state
        .read(cx)
        .library
        .iter()
        .flat_map(|category| &category.lists)
        .filter(|list| list.channels.iter().any(|member| member.id == channel.id))
        .map(|list| list.id)
        .collect();
    let view = cx.new(|_| ChannelLists {
        state: state.clone(),
        channel: channel.clone(),
        selected,
        busy: false,
        error: None,
        dialog: None,
    });
    let id = show(view.clone(), 420., window, cx);
    view.update(cx, |view, _| view.dialog = Some(id));
}

impl ChannelLists {
    fn toggle(&mut self, list: i64, on: bool) {
        if on {
            self.selected.insert(list);
        } else {
            self.selected.remove(&list);
        }
    }
}

impl Modal for ChannelLists {
    fn heading(&self, lang: Lang) -> SharedString {
        lang.edit_lists_title().into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        DialogFooter::new()
            .child(cancel_button(lang.cancel()))
            .child(submit_button(lang.save(), self.busy, cx))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let channel = self.channel.id.clone();
        let lists: Vec<i64> = self.selected.iter().copied().collect();
        run(
            &self.state,
            move |store, _| store.set_channel_lists(&channel, &lists),
            |view: &mut ChannelLists, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(()) => {
                        if let Some(id) = view.dialog {
                            window.close_dialog_by_id(id, cx);
                        }
                    }
                    Err(error) => view.error = Some(error_text(&error, cx).into()),
                }
                cx.notify();
            },
            window,
            cx,
        );
    }
}

impl Render for ChannelLists {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        let library = self.state.read(cx).library.clone();
        let empty = library.iter().all(|category| category.lists.is_empty());
        v_flex()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.channel.title.clone()),
            )
            .map(|this| {
                if empty {
                    this.child(hint(lang.no_lists_yet(), cx))
                } else {
                    this.child(list_checkboxes(&library, &self.selected, Self::toggle, cx))
                }
            })
            .when(!empty && self.selected.is_empty(), |this| {
                this.child(hint(
                    if self.channel.favorite_at.is_some() {
                        lang.leaves_every_list_favorite()
                    } else {
                        lang.leaves_every_list()
                    },
                    cx,
                ))
            })
            .children(self.error.clone().map(|error| error_line(error, cx)))
    }
}

type Work = Arc<dyn Fn(&Store) -> Result<()> + Send + Sync>;

enum Question {
    Delete(Target, String),
    ClearHistory,
}

/// A destructive action waiting for a yes.
struct Confirm {
    state: State,
    question: Question,
    work: Work,
    busy: bool,
    error: Option<SharedString>,
    dialog: Option<DialogId>,
}

fn confirm(state: &State, question: Question, work: Work, window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| Confirm {
        state: state.clone(),
        question,
        work,
        busy: false,
        error: None,
        dialog: None,
    });
    let id = show(view.clone(), 420., window, cx);
    view.update(cx, |view, _| view.dialog = Some(id));
}

pub(super) fn delete(state: &State, target: Target, name: &str, window: &mut Window, cx: &mut App) {
    let work: Work = match target {
        Target::Category(id) => Arc::new(move |store: &Store| store.delete_category(id)),
        Target::List(id) => Arc::new(move |store: &Store| store.delete_list(id)),
        Target::Tag(id) => Arc::new(move |store: &Store| store.delete_tag(id)),
    };
    let question = Question::Delete(target, name.to_owned());
    confirm(state, question, work, window, cx);
}

pub(super) fn clear_history(state: &State, window: &mut Window, cx: &mut App) {
    let work: Work = Arc::new(|store: &Store| store.clear_history());
    confirm(state, Question::ClearHistory, work, window, cx);
}

/// Whether the feed on screen belongs to what was just deleted.
fn shows_deleted(scope: &Scope, target: Target, library: &[Category]) -> bool {
    match (scope, target) {
        (Scope::Category(shown), Target::Category(id)) => *shown == id,
        (Scope::List(shown), Target::List(id)) => *shown == id,
        (Scope::Tag(shown), Target::Tag(id)) => *shown == id,
        (Scope::List(shown), Target::Category(id)) => library
            .iter()
            .filter(|category| category.id == id)
            .any(|category| category.lists.iter().any(|list| list.id == *shown)),
        _ => false,
    }
}

impl Modal for Confirm {
    fn heading(&self, lang: Lang) -> SharedString {
        match self.question {
            Question::Delete(Target::Category(_), _) => lang.delete_category_title(),
            Question::Delete(Target::List(_), _) => lang.delete_list_title(),
            Question::Delete(Target::Tag(_), _) => lang.delete_tag_title(),
            Question::ClearHistory => lang.clear_history_title(),
        }
        .into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        let label = match self.question {
            Question::Delete(..) => lang.delete(),
            Question::ClearHistory => lang.clear(),
        };
        // Not the primary button, so that Cancel keeps the initial focus and a
        // stray Enter destroys nothing.
        DialogFooter::new()
            .child(cancel_button(lang.cancel()))
            .child(submit_button(label, self.busy, cx).with_variant(ButtonVariant::Danger))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let library = self.state.read(cx).library.clone();
        let target = match self.question {
            Question::Delete(target, _) => Some(target),
            Question::ClearHistory => None,
        };
        let work = self.work.clone();
        let state = self.state.clone();
        run(
            &self.state,
            move |store, _| work(store),
            move |view: &mut Confirm, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(()) => {
                        state.update(cx, |state, cx| {
                            let gone = target.is_some_and(|target| {
                                shows_deleted(&state.query.scope, target, &library)
                            });
                            if gone {
                                state.update_query(|query| query.scope = Scope::All, cx);
                            }
                        });
                        if let Some(id) = view.dialog {
                            window.close_dialog_by_id(id, cx);
                        }
                    }
                    Err(error) => view.error = Some(error_text(&error, cx).into()),
                }
                cx.notify();
            },
            window,
            cx,
        );
    }
}

impl Render for Confirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        let library = self.state.read(cx).library.clone();
        let body = match &self.question {
            Question::Delete(Target::Category(id), name) => {
                let lists = library
                    .iter()
                    .find(|category| category.id == *id)
                    .map_or(0, |category| category.lists.len());
                lang.delete_category_body(name, lists)
            }
            Question::Delete(Target::List(id), name) => {
                let channels = library
                    .iter()
                    .flat_map(|category| &category.lists)
                    .find(|list| list.id == *id)
                    .map_or(0, |list| list.channels.len());
                lang.delete_list_body(name, channels)
            }
            Question::Delete(Target::Tag(_), name) => lang.delete_tag_body(name),
            Question::ClearHistory => lang.clear_history_body().to_owned(),
        };
        let removes_channels = matches!(
            self.question,
            Question::Delete(Target::Category(_) | Target::List(_), _)
        );
        v_flex()
            .gap_2()
            .child(body)
            .when(removes_channels, |this| {
                this.child(hint(lang.delete_keeps(), cx))
            })
            .children(self.error.clone().map(|error| error_line(error, cx)))
    }
}
