//! Adding channels: pasted handles and links, search by name, and Takeout.

use super::{
    files::{ReadError, pick_file, read_limited},
    manage::{TextField, list_checkboxes},
    *,
};
use channel_shelf_core::{
    ChannelInfo, Error, share,
    youtube::{self, ChannelRef},
};
use gpui_kit::component::{
    Icon, IconName, Sizable as _,
    form::v_form,
    h_flex,
    input::{IndentInline, Input, InputEvent, InputState, OutdentInline, Textarea, TextareaState},
    v_flex,
};
use std::collections::BTreeSet;

struct Line {
    message: SharedString,
    added: bool,
}

struct Found {
    channel: ChannelInfo,
    added: bool,
}

/// Where the channels go.
#[derive(Clone)]
enum Destination {
    Lists(Vec<i64>),
    /// The first list, created along with its category.
    New {
        category: String,
        name: String,
    },
}

impl Destination {
    fn lists(&self, store: &Store) -> Result<Vec<i64>> {
        match self {
            Self::Lists(lists) => Ok(lists.clone()),
            Self::New { category, name } => {
                let category = store.create_category(category)?;
                Ok(vec![store.create_list(category, name)?])
            }
        }
    }
}

fn add_to(store: &Store, lists: &[i64], channel: &ChannelInfo) -> Result<()> {
    lists
        .iter()
        .try_for_each(|list| store.add_channel(*list, channel))
}

/// The handles and links in the pasted text, each one once.
fn pieces(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    text.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|piece| !piece.is_empty() && seen.insert(*piece))
        .map(str::to_owned)
        .collect()
}

/// Runs the window's own focus traversal, which stays inside the dialog.
fn leave(traversal: &str, window: &mut Window, cx: &mut App) {
    cx.stop_propagation();
    if let Ok(action) = cx.build_action(traversal, None) {
        window.dispatch_action(action, cx);
    }
}

struct AddChannels {
    state: State,
    text: Entity<TextareaState>,
    search: Entity<InputState>,
    category: TextField,
    list_name: TextField,
    selected: BTreeSet<i64>,
    /// `(done, total)` while pasted lines are resolved.
    progress: Option<(usize, usize)>,
    searching: bool,
    importing: bool,
    lines: Vec<Line>,
    found: Option<Vec<Found>>,
    search_error: Option<SharedString>,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

pub(super) fn open(state: &State, list: Option<i64>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| AddChannels::new(state, list, window, cx));
    show(view, 520., window, cx);
}

impl AddChannels {
    fn new(state: &State, list: Option<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let lang = Lang::get(cx);
        let mut lists = state
            .read(cx)
            .library
            .iter()
            .flat_map(|category| &category.lists)
            .map(|list| list.id);
        // A single list needs no choosing.
        let only = lists.next().filter(|_| lists.next().is_none());
        let selected = list.or(only).into_iter().collect();

        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(4)
                .placeholder(lang.handles_placeholder())
        });
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(lang.search_placeholder()));
        let subscriptions = vec![
            cx.subscribe_in(&text, window, |this, _, event, window, cx| match event {
                // Plain Enter starts a new line.
                InputEvent::PressEnter {
                    secondary: true, ..
                } => this.add_pasted(window, cx),
                InputEvent::Change => {
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            }),
        ];
        Self {
            state: state.clone(),
            text,
            search,
            category: TextField::new(
                "",
                lang.category_placeholder(),
                |view: &mut Self| view.category.error = None,
                window,
                cx,
            ),
            list_name: TextField::new(
                "",
                lang.list_name_placeholder(),
                |view: &mut Self| view.list_name.error = None,
                window,
                cx,
            ),
            selected,
            progress: None,
            searching: false,
            importing: false,
            lines: Vec::new(),
            found: None,
            search_error: None,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn busy(&self) -> bool {
        self.progress.is_some() || self.importing
    }

    fn has_no_lists(&self, cx: &App) -> bool {
        let state = self.state.read(cx);
        state.loaded
            && state
                .library
                .iter()
                .all(|category| category.lists.is_empty())
    }

    fn toggle(&mut self, list: i64, on: bool) {
        self.error = None;
        if on {
            self.selected.insert(list);
        } else {
            self.selected.remove(&list);
        }
    }

    /// The chosen lists, or `None` after saying what is missing.
    fn destination(&mut self, cx: &mut Context<Self>) -> Option<Destination> {
        let lang = Lang::get(cx);
        if self.has_no_lists(cx) {
            let (category, name) = (self.category.value(cx), self.list_name.value(cx));
            let empty = || Some(lang.error_message(&Error::EmptyName).into());
            if category.is_empty() {
                self.category.error = empty();
            }
            if name.is_empty() {
                self.list_name.error = empty();
            }
            cx.notify();
            return (!category.is_empty() && !name.is_empty())
                .then_some(Destination::New { category, name });
        }
        if self.selected.is_empty() {
            self.error = Some(lang.pick_a_list().into());
            cx.notify();
            return None;
        }
        Some(Destination::Lists(self.selected.iter().copied().collect()))
    }

    /// Resolves the pasted lines one at a time, so progress shows and closing
    /// the dialog stops the rest.
    fn add_pasted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let pieces = pieces(&self.text.read(cx).value());
        if pieces.is_empty() {
            self.error = Some(Lang::get(cx).handles_empty().into());
            cx.notify();
            return;
        }
        let Some(destination) = self.destination(cx) else {
            return;
        };
        let total = pieces.len();
        self.progress = Some((0, total));
        self.lines.clear();
        self.error = None;
        cx.notify();

        let state = self.state.clone();
        let api_key = state.read(cx).usable_key();
        let prepare = state
            .read(cx)
            .background(move |store, _| destination.lists(store));
        cx.spawn_in(window, async move |view, cx| {
            let lists = match prepare.await {
                Ok(lists) => lists,
                Err(error) => {
                    view.update(cx, |view, cx| {
                        view.progress = None;
                        view.error = Some(error_text(&error, cx).into());
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            state.update(cx, |state, cx| state.reload(cx));
            view.update(cx, |view, _| {
                view.selected = lists.iter().copied().collect()
            })
            .ok();

            let mut failed = Vec::new();
            let mut added = 0;
            for (index, piece) in pieces.into_iter().enumerate() {
                if view.upgrade().is_none() {
                    break;
                }
                let (lists, api_key, input) = (lists.clone(), api_key.clone(), piece.clone());
                let Ok(work) = cx.update(|_, cx| {
                    state.read(cx).background(move |store, http| {
                        let reference: ChannelRef = youtube::parse_inputs(&input)
                            .into_iter()
                            .next()
                            .unwrap_or_else(|| Err(Error::BadInput(input.clone())))?;
                        let channel = youtube::resolve(http, &reference, api_key.as_deref())?;
                        add_to(store, &lists, &channel)?;
                        Ok::<_, Error>(channel.title)
                    })
                }) else {
                    return;
                };
                let result = work.await;
                if result.is_ok() {
                    added += 1;
                    state.update(cx, |state, cx| state.reload(cx));
                } else {
                    failed.push(piece.clone());
                }
                view.update(cx, |view, cx| {
                    let lang = Lang::get(cx);
                    view.progress = Some((index + 1, total));
                    view.lines.push(match result {
                        Ok(title) => Line {
                            message: lang.added(&title).into(),
                            added: true,
                        },
                        Err(error) => Line {
                            message: format!("{piece}: {}", lang.error_message(&error)).into(),
                            added: false,
                        },
                    });
                    cx.notify();
                })
                .ok();
            }
            if added > 0 {
                state.update(cx, |state, cx| state.refresh(false, cx));
            }
            view.update_in(cx, |view, window, cx| {
                view.progress = None;
                // Only what failed stays, ready to be corrected.
                let rest = failed.join("\n");
                view.text
                    .update(cx, |text, cx| text.set_value(rest, window, cx));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn run_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_owned();
        let Some(api_key) = self.state.read(cx).usable_key() else {
            return;
        };
        if self.searching || query.is_empty() {
            return;
        }
        self.searching = true;
        self.search_error = None;
        cx.notify();
        let work = self
            .state
            .read(cx)
            .background(move |_, http| youtube::search_channels(http, &query, &api_key));
        cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            view.update(cx, |view, cx| {
                view.searching = false;
                match result {
                    Ok(channels) => {
                        view.found = Some(
                            channels
                                .into_iter()
                                .map(|channel| Found {
                                    channel,
                                    added: false,
                                })
                                .collect(),
                        );
                    }
                    Err(error) => {
                        view.found = None;
                        view.search_error = Some(error_text(&error, cx).into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn add_found(&mut self, channel: ChannelInfo, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let Some(destination) = self.destination(cx) else {
            return;
        };
        let id = channel.id.clone();
        let state = self.state.clone();
        run(
            &self.state,
            move |store, _| {
                let lists = destination.lists(store)?;
                add_to(store, &lists, &channel)?;
                Ok(lists)
            },
            move |view: &mut Self, result, _, cx| {
                match result {
                    Ok(lists) => {
                        view.selected = lists.into_iter().collect();
                        for found in view.found.iter_mut().flatten() {
                            found.added |= found.channel.id == id;
                        }
                        state.update(cx, |state, cx| state.refresh(false, cx));
                    }
                    Err(error) => view.search_error = Some(error_text(&error, cx).into()),
                }
                cx.notify();
            },
            window,
            cx,
        );
    }

    fn import_takeout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        // Said before the file picker opens, not after.
        let Some(destination) = self.destination(cx) else {
            return;
        };
        let chosen = pick_file(cx);
        let state = self.state.clone();
        self.importing = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let chosen = chosen.await;
            let picker_error = chosen.as_ref().err().cloned();
            let result = match chosen {
                Ok(Some(path)) if view.upgrade().is_some() => {
                    let work = cx.update(|_, cx| {
                        state.read(cx).background(move |store, _| {
                            let channels = share::parse_takeout(&read_limited(&path)?)?;
                            let lists = destination.lists(store)?;
                            let added = channels
                                .iter()
                                .filter(|channel| add_to(store, &lists, channel).is_ok())
                                .count();
                            Ok::<_, ReadError>((lists, added, channels.len()))
                        })
                    });
                    match work {
                        Ok(work) => Some(work.await),
                        Err(_) => None,
                    }
                }
                _ => None,
            };
            if let Some(Ok((_, added, _))) = &result
                && *added > 0
            {
                state.update(cx, |state, cx| {
                    state.reload(cx);
                    state.refresh(false, cx);
                });
            }
            view.update(cx, |view, cx| {
                let lang = Lang::get(cx);
                view.importing = false;
                match result {
                    Some(Ok((lists, added, total))) => {
                        view.selected = lists.into_iter().collect();
                        view.lines = vec![Line {
                            message: lang.added_count(added, total).into(),
                            added: true,
                        }];
                    }
                    Some(Err(ReadError::Core(Error::NotAnExport))) => {
                        view.error = Some(lang.takeout_none().into())
                    }
                    Some(Err(error)) => view.error = Some(error.message(lang).into()),
                    None => {
                        if let Some(message) = picker_error {
                            view.error = Some(message.into());
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_search(&self, lang: Lang, cx: &mut Context<Self>) -> Div {
        let rows = self.found.iter().flatten().map(|found| {
            let channel = found.channel.clone();
            let action = if found.added {
                hint(lang.added_mark(), cx).into_any_element()
            } else {
                Button::new(SharedString::from(channel.id.clone()))
                    .outline()
                    .small()
                    .label(lang.add())
                    .disabled(self.busy())
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.add_found(channel.clone(), window, cx)
                    }))
                    .into_any_element()
            };
            h_flex()
                .gap_2()
                .justify_between()
                .child(
                    v_flex()
                        .min_w_0()
                        .child(div().truncate().child(found.channel.title.clone()))
                        .children(found.channel.handle.clone().map(|handle| {
                            let at = if handle.starts_with('@') { "" } else { "@" };
                            hint(format!("{at}{handle}"), cx)
                        })),
                )
                .child(action)
        });
        let rows = rows.collect::<Vec<_>>();
        v_flex()
            .gap_2()
            .child(div().text_sm().child(lang.search_label()))
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.search)))
                    .child(
                        Button::new("search")
                            .label(lang.search())
                            .loading(self.searching)
                            .disabled(self.searching)
                            .on_click(
                                cx.listener(|view, _, window, cx| view.run_search(window, cx)),
                            ),
                    ),
            )
            .children(self.search_error.clone().map(|error| error_line(error, cx)))
            .when(self.found.as_ref().is_some_and(Vec::is_empty), |this| {
                this.child(hint(lang.search_empty(), cx))
            })
            .child(
                div()
                    .id("found")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .child(v_flex().gap_2().p_1().children(rows)),
            )
            .when(self.found.is_some(), |this| {
                this.child(h_flex().child(crate::brand::youtube(cx.theme().is_dark(), cx)))
            })
    }

    fn render_lines(&self, cx: &App) -> Stateful<Div> {
        let rows = self.lines.iter().map(|line| {
            let (icon, color) = if line.added {
                (IconName::CircleCheck, cx.theme().success)
            } else {
                (IconName::CircleX, cx.theme().danger)
            };
            h_flex()
                .gap_2()
                .items_start()
                .child(Icon::new(icon).small().mt_0p5().text_color(color))
                .child(div().flex_1().min_w_0().child(line.message.clone()))
        });
        div()
            .id("results")
            .max_h(px(140.))
            .overflow_y_scroll()
            .text_sm()
            .child(v_flex().gap_1().children(rows))
    }
}

impl Modal for AddChannels {
    fn heading(&self, lang: Lang) -> SharedString {
        lang.add_channels_title().into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        let finished = !self.busy()
            && self.lines.iter().any(|line| line.added)
            && self.text.read(cx).value().trim().is_empty();
        let close = if finished {
            lang.close()
        } else {
            lang.cancel()
        };
        DialogFooter::new().child(cancel_button(close)).child(
            Button::new("submit")
                .primary()
                .label(lang.add_channels_submit())
                .loading(self.progress.is_some())
                .disabled(self.busy())
                .on_click(cx.listener(|view, _, window, cx| view.add_pasted(window, cx))),
        )
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.focus_handle(cx).is_focused(window) {
            self.run_search(window, cx);
        } else {
            self.add_pasted(window, cx);
        }
    }
}

impl Render for AddChannels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        let no_lists = self.has_no_lists(cx);
        let library = self.state.read(cx).library.clone();
        let has_key = self.state.read(cx).usable_key().is_some();

        v_flex()
            .gap_4()
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_sm().child(lang.handles_label()))
                    .child(
                        div()
                            // Tab leaves the field like any other; a list of
                            // handles has no use for indentation.
                            .capture_action(|_: &IndentInline, window, cx| {
                                leave("root::Tab", window, cx);
                            })
                            .capture_action(|_: &OutdentInline, window, cx| {
                                leave("root::TabPrev", window, cx);
                            })
                            .child(Textarea::new(&self.text).disabled(self.busy())),
                    )
                    .child(hint(lang.handles_hint(), cx)),
            )
            .children(
                self.progress.map(|(done, total)| {
                    hint(lang.adding_progress((done + 1).min(total), total), cx)
                }),
            )
            .when(!self.lines.is_empty(), |this| {
                this.child(self.render_lines(cx))
            })
            .map(|this| {
                if no_lists {
                    this.child(
                        v_flex().gap_2().child(hint(lang.first_list(), cx)).child(
                            v_form()
                                .child(self.category.render(lang.category()))
                                .child(self.list_name.render(lang.list_name())),
                        ),
                    )
                } else {
                    this.child(
                        v_flex()
                            .gap_2()
                            .child(div().text_sm().child(lang.target_lists()))
                            .child(list_checkboxes(&library, &self.selected, Self::toggle, cx)),
                    )
                }
            })
            .children(self.error.clone().map(|error| error_line(error, cx)))
            .when(has_key, |this| this.child(self.render_search(lang, cx)))
            .child(
                v_flex()
                    .gap_1()
                    .items_start()
                    .child(
                        Button::new("takeout")
                            .outline()
                            .small()
                            .icon(IconName::File)
                            .label(lang.takeout())
                            .loading(self.importing)
                            .disabled(self.busy())
                            .on_click(
                                cx.listener(|view, _, window, cx| view.import_takeout(window, cx)),
                            ),
                    )
                    .child(hint(lang.takeout_hint(), cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;

    #[test]
    fn pasted_text_splits_into_unique_pieces() {
        assert_eq!(
            pieces(" @a, @b;\n\n@a  https://youtu.be/x "),
            ["@a", "@b", "https://youtu.be/x"]
        );
        assert!(pieces(" ,; \n").is_empty());
    }
}
