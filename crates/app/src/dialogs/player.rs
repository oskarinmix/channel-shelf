//! The terms to accept before using YouTube's services, and the player's settings.

use super::*;
use crate::player::{self, Deletion, OpenIn, Support};
use gpui_kit::component::{IconName, Selectable as _, Sizable as _, h_flex, v_flex};

const PRIVACY: &str = "https://github.com/oskarinmix/channel-shelf/blob/main/PRIVACY.md";
const TERMS: &str = "https://github.com/oskarinmix/channel-shelf/blob/main/TERMS.md";
const YOUTUBE_TERMS: &str = "https://www.youtube.com/t/terms";
const GOOGLE_PRIVACY: &str = "https://policies.google.com/privacy";
const WEBVIEW: &str = "https://developer.microsoft.com/microsoft-edge/webview2/consumer/";

type Next = Box<dyn FnOnce(&mut Window, &mut App)>;

struct Terms {
    state: State,
    /// What to play once accepted; it can also go to the browser.
    video: Option<Video>,
    next: Option<Next>,
}

pub(super) fn terms_to_play(state: &State, video: &Video, window: &mut Window, cx: &mut App) {
    open(state, Some(video.clone()), None, window, cx);
}

/// For a saved key that waits for the terms.
pub(super) fn terms_for_key(state: &State, window: &mut Window, cx: &mut App) {
    open(state, None, None, window, cx);
}

/// Runs `next` only if the user accepts.
pub(super) fn terms(
    state: &State,
    next: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    open(state, None, Some(Box::new(next)), window, cx);
}

fn open(
    state: &State,
    video: Option<Video>,
    next: Option<Next>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|_| Terms {
        state: state.clone(),
        video,
        next,
    });
    show(view, 480., window, cx);
}

impl Terms {
    fn use_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.close_dialog(cx);
        let Some(video) = self.video.take() else {
            return;
        };
        self.state.update(cx, |state, cx| {
            state.set_open_in(OpenIn::Browser, cx);
            state.open_in_browser(&video, cx);
        });
    }
}

impl Modal for Terms {
    fn heading(&self, lang: Lang) -> SharedString {
        lang.terms_title().into()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> DialogFooter {
        let lang = Lang::get(cx);
        let footer = DialogFooter::new();
        if self.video.is_some() {
            footer
                .child(
                    Button::new("use-browser")
                        .label(lang.terms_use_browser())
                        .on_click(cx.listener(|view, _, window, cx| view.use_browser(window, cx))),
                )
                .child(submit_button(lang.terms_agree_and_play(), false, cx))
        } else {
            footer
                .child(cancel_button(lang.terms_not_now()))
                .child(submit_button(lang.terms_agree(), false, cx))
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.close_dialog(cx);
        let video = self.video.take();
        self.state.update(cx, |state, cx| {
            state.accept_terms(cx);
            if let Some(video) = video {
                state.open_video(&video, cx);
            }
        });
        if let Some(next) = self.next.take() {
            // It may use the dialog below, which is not reachable from here.
            window.defer(cx, next);
        }
    }
}

impl Render for Terms {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        v_flex()
            .gap_3()
            .child(lang.terms_services())
            .child(lang.terms_tracking())
            .child(lang.terms_agreement())
            .when(self.state.read(cx).key_waits_for_terms(), |this| {
                this.child(lang.terms_key_waits())
            })
            .child(links(lang))
    }
}

/// Always within reach: YouTube asks for it.
pub(super) fn links(lang: Lang) -> Div {
    let link = |id: &'static str, label: &'static str, address: &'static str| {
        Button::new(id)
            .link()
            .small()
            .label(label)
            .on_click(move |_, _, cx| cx.open_url(address))
    };
    h_flex()
        .flex_wrap()
        .gap_x_3()
        .gap_y_1()
        .child(link("link-privacy", lang.link_privacy(), PRIVACY))
        .child(link("link-terms", lang.link_terms(), TERMS))
        .child(link(
            "link-youtube-terms",
            lang.link_youtube_terms(),
            YOUTUBE_TERMS,
        ))
        .child(link(
            "link-google-privacy",
            lang.link_google_privacy(),
            GOOGLE_PRIVACY,
        ))
}

/// Nothing on systems without the player.
pub(super) fn section(state: &State, lang: Lang, cx: &App) -> Option<Div> {
    let support = player::support();
    if support == Support::No {
        return None;
    }
    let section = super::settings::section(lang.player(), cx);
    if support == Support::NoRuntime {
        return Some(
            section.child(hint(lang.player_needs_webview(), cx)).child(
                h_flex().child(
                    Button::new("get-webview")
                        .outline()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label(lang.get_webview())
                        .on_click(|_, _, cx| cx.open_url(WEBVIEW)),
                ),
            ),
        );
    }
    let current = state.read(cx);
    let deletion = current.deletion;
    let chosen = current.open_in;
    let choices = [
        (OpenIn::App, "open-in-app", lang.open_in_app()),
        (
            OpenIn::Browser,
            "open-in-browser",
            lang.open_in_browser_choice(),
        ),
    ]
    .map(|(value, id, label)| {
        let state = state.clone();
        Button::new(id)
            .map(|button| {
                if chosen == value {
                    button.primary()
                } else {
                    button.outline()
                }
            })
            .small()
            .label(label)
            .selected(chosen == value)
            .on_click(move |_, _, cx| state.update(cx, |state, cx| state.set_open_in(value, cx)))
    });
    let (to_sign_in, to_delete) = (state.clone(), state.clone());
    Some(
        section
            .child(
                h_flex()
                    .gap_2()
                    .justify_between()
                    .child(lang.open_videos_in())
                    .child(h_flex().gap_1().children(choices)),
            )
            .child(hint(lang.sign_in_explained(), cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("sign-in")
                            .outline()
                            .small()
                            .label(lang.sign_in())
                            .disabled(deletion != Deletion::None)
                            .on_click(move |_, window, cx| sign_in(&to_sign_in, window, cx)),
                    )
                    .child(
                        Button::new("delete-player-data")
                            .ghost()
                            .small()
                            .label(lang.delete_player_data())
                            .loading(deletion == Deletion::Running)
                            .disabled(deletion == Deletion::Running)
                            .on_click(move |_, _, cx| {
                                to_delete.update(cx, |state, cx| state.delete_player_data(true, cx))
                            }),
                    ),
            )
            .child(hint(
                if deletion == Deletion::Pending {
                    lang.player_data_pending()
                } else {
                    lang.delete_player_data_explained()
                },
                cx,
            )),
    )
}

fn sign_in(state: &State, window: &mut Window, cx: &mut App) {
    let start = {
        let state = state.clone();
        move |window: &mut Window, cx: &mut App| {
            // The page would stay behind the settings.
            window.close_all_dialogs(cx);
            state.update(cx, |state, cx| state.sign_in(cx));
        }
    };
    if state.read(cx).terms_accepted {
        start(window, cx);
    } else {
        terms(state, start, window, cx);
    }
}
