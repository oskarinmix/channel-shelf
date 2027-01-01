//! Language, theme, API key, backup, updates and about.

use super::*;
use crate::{
    state::ThemeChoice,
    updates::{self, Update},
};
use channel_shelf_core::youtube;
use gpui_kit::component::{
    IconName, Selectable as _, Sizable as _, h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};

const KEY_GUIDE: &str = "https://developers.google.com/youtube/v3/getting-started";

enum KeyStatus {
    Saved,
    Removed,
    Failed(SharedString),
}

struct Settings {
    state: State,
    key: Entity<InputState>,
    testing: bool,
    key_status: Option<KeyStatus>,
    checking: bool,
    update: Option<Result<Update>>,
    _key_changes: Subscription,
    _state_changes: Subscription,
}

pub(super) fn open(state: &State, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| {
        let key = cx.new(|cx| InputState::new(window, cx).masked(true));
        let changes = cx.subscribe(&key, |view: &mut Settings, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                view.key_status = None;
                cx.notify();
            }
        });
        Settings {
            state: state.clone(),
            key,
            testing: false,
            key_status: None,
            checking: false,
            update: None,
            _key_changes: changes,
            _state_changes: cx.observe(state, |_, _, cx| cx.notify()),
        }
    });
    show(view, 520., window, cx);
}

impl Settings {
    fn test_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.testing {
            return;
        }
        let key = self.key.read(cx).value().trim().to_owned();
        if key.is_empty() {
            let message = Lang::get(cx).api_key_empty().into();
            self.key_status = Some(KeyStatus::Failed(message));
            cx.notify();
            return;
        }
        if !self.state.read(cx).terms_accepted {
            let view = cx.weak_entity();
            let again = move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| view.test_key(window, cx)).ok();
            };
            return player::terms(&self.state, again, window, cx);
        }
        self.testing = true;
        self.key_status = None;
        cx.notify();
        let state = self.state.clone();
        let work = state.read(cx).background({
            let key = key.clone();
            move |_, http| youtube::check_key(http, &key)
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            // Saved even if the dialog was closed while testing: it was asked for.
            if result.is_ok() {
                state.update(cx, |state, cx| state.set_api_key(Some(key), cx));
            }
            view.update_in(cx, |view, window, cx| {
                view.testing = false;
                view.key_status = Some(match result {
                    Ok(()) => {
                        view.key.update(cx, |key, cx| key.set_value("", window, cx));
                        KeyStatus::Saved
                    }
                    Err(error) => KeyStatus::Failed(error_text(&error, cx).into()),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.set_api_key(None, cx));
        self.key_status = Some(KeyStatus::Removed);
        cx.notify();
    }

    fn check_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.update = None;
        cx.notify();
        let work = self
            .state
            .read(cx)
            .background(|_, http| updates::check(http));
        cx.spawn_in(window, async move |view, cx| {
            let result = work.await;
            view.update(cx, |view, cx| {
                view.checking = false;
                view.update = Some(result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_general(&self, lang: Lang, cx: &mut Context<Self>) -> Div {
        let choice = |id: &'static str, label: &'static str, selected: bool| {
            Button::new(id)
                .map(|button| {
                    if selected {
                        button.primary()
                    } else {
                        button.outline()
                    }
                })
                .small()
                .label(label)
                .selected(selected)
        };
        let languages =
            [(Lang::En, "en", "English"), (Lang::Es, "es", "Español")].map(|(value, id, label)| {
                choice(id, label, lang == value).on_click(cx.listener(move |view, _, _, cx| {
                    view.state
                        .update(cx, |state, cx| state.set_language(value, cx));
                    // Messages already built are in the old language.
                    view.key_status = None;
                    view.update = None;
                    cx.notify();
                }))
            });
        let current = self.state.read(cx).theme;
        let themes = [
            (ThemeChoice::System, "system", lang.theme_system()),
            (ThemeChoice::Light, "light", lang.theme_light()),
            (ThemeChoice::Dark, "dark", lang.theme_dark()),
        ]
        .map(|(value, id, label)| {
            choice(id, label, current == value).on_click(cx.listener(move |view, _, window, cx| {
                view.state
                    .update(cx, |state, cx| state.set_theme(value, window, cx));
                cx.notify();
            }))
        });
        let row = |label: &'static str| {
            h_flex()
                .gap_2()
                .justify_between()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
        };
        v_flex()
            .gap_2()
            .child(row(lang.language()).child(h_flex().gap_1().children(languages)))
            .child(row(lang.theme()).child(h_flex().gap_1().children(themes)))
    }

    fn render_key(&self, lang: Lang, cx: &mut Context<Self>) -> Div {
        let state = self.state.read(cx);
        let (saved, waiting) = (state.api_key.is_some(), state.key_waits_for_terms());
        let status = self.key_status.as_ref().map(|status| match status {
            KeyStatus::Saved => success(lang.api_key_works(), cx),
            KeyStatus::Removed => success(lang.api_key_removed(), cx),
            KeyStatus::Failed(message) => error_line(message.clone(), cx),
        });
        section(lang.api_key(), cx)
            .child(hint(lang.api_key_explained(), cx))
            .child(
                h_flex().child(
                    Button::new("key-guide")
                        .link()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label(lang.api_key_create())
                        .on_click(|_, _, cx| cx.open_url(KEY_GUIDE)),
                ),
            )
            .when(saved, |this| {
                this.child(div().text_sm().child(lang.api_key_saved()))
            })
            .when(waiting, |this| {
                this.child(hint(lang.terms_key_waits(), cx)).child(
                    h_flex().child(
                        Button::new("review-terms")
                            .outline()
                            .small()
                            .label(lang.terms_review())
                            .on_click(cx.listener(|view, _, window, cx| {
                                terms_for_key(&view.state, window, cx)
                            })),
                    ),
                )
            })
            .child(Input::new(&self.key).mask_toggle())
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("test-key")
                            .outline()
                            .small()
                            .label(lang.test_and_save())
                            .loading(self.testing)
                            .disabled(self.testing)
                            .on_click(cx.listener(|view, _, window, cx| view.test_key(window, cx))),
                    )
                    .when(saved, |this| {
                        this.child(
                            Button::new("remove-key")
                                .ghost()
                                .small()
                                .label(lang.remove_key())
                                .disabled(self.testing)
                                .on_click(cx.listener(|view, _, _, cx| view.remove_key(cx))),
                        )
                    }),
            )
            .children(status)
            .child(hint(lang.api_key_storage(), cx))
    }

    fn render_data(&self, lang: Lang, cx: &mut Context<Self>) -> Div {
        section(lang.data(), cx)
            .child(hint(lang.data_hint(), cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("backup")
                            .outline()
                            .small()
                            .label(lang.back_up())
                            .on_click(cx.listener(|view, _, window, cx| {
                                files::backup(&view.state, window, cx)
                            })),
                    )
                    .child(
                        Button::new("restore")
                            .outline()
                            .small()
                            .label(lang.restore())
                            .on_click(cx.listener(|view, _, window, cx| {
                                files::import(&view.state, window, cx)
                            })),
                    ),
            )
    }

    fn render_updates(&self, lang: Lang, cx: &mut Context<Self>) -> Div {
        let outcome = self.update.as_ref().map(|update| match update {
            Ok(Update::UpToDate) => div().text_sm().child(lang.up_to_date()),
            Ok(Update::NoReleases) => div().text_sm().child(lang.no_releases()),
            Ok(Update::Available { version, url }) => {
                let url = url.clone();
                v_flex()
                    .gap_2()
                    .items_start()
                    .text_sm()
                    .child(lang.update_available(version))
                    .child(
                        Button::new("open-release")
                            .primary()
                            .small()
                            .icon(IconName::ExternalLink)
                            .label(lang.open_release())
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
            }
            Err(error) => error_line(lang.error_message(error), cx),
        });
        section(lang.updates(), cx)
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(hint(lang.version_line(updates::VERSION), cx))
                    .child(
                        Button::new("check-updates")
                            .outline()
                            .small()
                            .label(lang.check_updates())
                            .loading(self.checking)
                            .disabled(self.checking)
                            .on_click(
                                cx.listener(|view, _, window, cx| view.check_updates(window, cx)),
                            ),
                    ),
            )
            .children(outcome)
            .child(player::links(lang))
            .child(hint(
                format!("{} · {}", lang.licence(), lang.not_affiliated()),
                cx,
            ))
    }
}

pub(super) fn section(title: &'static str, cx: &App) -> Div {
    v_flex()
        .gap_2()
        .pt_3()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
}

fn success(message: &'static str, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().success)
        .child(message)
}

impl Modal for Settings {
    fn heading(&self, lang: Lang) -> SharedString {
        lang.settings_title().into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        DialogFooter::new().child(cancel_button(Lang::get(cx).close()))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Enter means something only while typing the key.
        if self.key.focus_handle(cx).is_focused(window) {
            self.test_key(window, cx);
        }
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        v_flex()
            .gap_3()
            .child(self.render_general(lang, cx))
            .children(player::section(&self.state, lang, cx))
            .child(self.render_key(lang, cx))
            .child(self.render_data(lang, cx))
            .child(self.render_updates(lang, cx))
    }
}
