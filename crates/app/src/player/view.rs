//! The player, in the place of the feed: our bar on top, YouTube's page below.

use super::{
    PlayerEvent, Target, folder,
    rules::{self, Message, PLAYING, Pause},
    web::{self, Event, Kind, Web},
};
use crate::{i18n::Lang, state::AppState};
use channel_shelf_core::{Video, is_video_id};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use std::{cell::Cell, time::Duration};

const PATIENCE: Duration = Duration::from_secs(15);
/// For the window to get to its new size.
const SETTLED: Duration = Duration::from_millis(300);
/// The width YouTube asks for at least in a 16:9 player.
const SMALLEST: Pixels = px(480.);

pub struct Player {
    state: Entity<AppState>,
    /// On screen, or to come back to after signing in.
    video: Option<Box<Video>>,
    autoplay: bool,
    signing_in: bool,
    /// The host of the sign-in page.
    host: SharedString,
    live: Option<Live>,
    building: bool,
    /// Counts loads, to ignore what the previous ones still say.
    load: u64,
    /// Nobody would see the video, so the load waits.
    waiting: bool,
    pause: Pause,
    problem: Option<Problem>,
    full_screen: bool,
    /// Something of the app is in the place of the page.
    covered: bool,
    closed: bool,
    /// The page, for the keyboard.
    page: FocusHandle,
    _late: Option<Task<()>>,
    _nudge: Option<Task<()>>,
    _subscriptions: [Subscription; 5],
}

/// Where the page is, the scale of the window, and the zoom of ours.
type Place = (Bounds<Pixels>, f32, Option<f64>);

/// A working WebView2 control. Closed when dropped.
struct Live {
    kind: Kind,
    web: Web,
    placed: Cell<Option<Place>>,
    shown: Cell<bool>,
    _events: Task<()>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Problem {
    /// Goes away if the video starts after all.
    Slow,
    /// With YouTube's code.
    CannotPlay(i32),
    Stopped,
    OnlyGoogle,
}

impl EventEmitter<PlayerEvent> for Player {}

impl Player {
    pub fn new(
        state: Entity<AppState>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let page = cx.focus_handle().tab_stop(true);
        let subscriptions = [
            // gpui does not know about the control's own focus. Both also run when
            // the window becomes active or stops being it.
            cx.on_focus(&page, window, |this, _, _| {
                if let Some(live) = &this.live {
                    live.web.focus();
                }
            }),
            cx.on_blur(&page, window, |this, window, _| {
                // In an inactive window this would bring it back to the front.
                if let Some(live) = &this.live
                    && window.is_window_active()
                {
                    live.web.release_focus();
                }
            }),
            cx.observe_window_visibility(window, |this, visibility, window, cx| {
                if !visibility.is_visible() {
                    this.pause();
                } else if this.waiting {
                    this.start(window, cx);
                }
            }),
            cx.observe_window_bounds(window, |this, _, _| {
                if let Some(live) = &this.live {
                    live.web.window_moved();
                }
            }),
            cx.observe_global::<Lang>(|_, cx| cx.notify()),
        ];
        let mut player = Self {
            state,
            video: None,
            autoplay: true,
            signing_in: false,
            host: SharedString::default(),
            live: None,
            building: false,
            load: 0,
            waiting: false,
            pause: Pause::new(true),
            problem: None,
            full_screen: false,
            covered: false,
            closed: false,
            page,
            _late: None,
            _nudge: None,
            _subscriptions: subscriptions,
        };
        player.aim(target);
        player.start(window, cx);
        player
    }

    pub fn show(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let same = match (&target, &self.video) {
            (Target::Video(new), Some(old)) => new.id == old.id && !self.signing_in,
            (Target::SignIn, _) => self.signing_in,
            _ => false,
        };
        if !same || self.problem.is_some() {
            self.aim(target);
            self.start(window, cx);
        }
    }

    pub fn pause(&mut self) {
        // Google's pages get no script.
        if self.signing_in {
            return;
        }
        // For a video that has not been loaded yet.
        self.autoplay = false;
        if self.pause.ask()
            && let Some(live) = &self.live
        {
            live.web.pause();
        }
    }

    /// Stops the sound at once. The control must go before the window does.
    pub fn shut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closed = true;
        self.live = None;
        self.set_full_screen(false, window, cx);
    }

    /// Nothing else of the app should be on screen.
    pub fn is_full_screen(&self) -> bool {
        self.full_screen
    }

    fn aim(&mut self, target: Target) {
        match target {
            Target::Video(video) => {
                self.video = Some(video);
                self.autoplay = true;
                self.signing_in = false;
            }
            Target::SignIn => self.signing_in = true,
        }
    }

    fn kind(&self, cx: &App) -> Kind {
        if self.signing_in {
            Kind::SignIn
        } else {
            Kind::Player {
                signed_in: self.state.read(cx).signed_in,
            }
        }
    }

    /// Loads what the player should show now.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load += 1;
        self.problem = None;
        self.host = SharedString::default();
        self.pause = Pause::new(self.autoplay);
        self._late = None;
        self.set_full_screen(false, window, cx);
        cx.notify();

        // Nothing may sound where nobody sees it. What covers the page also has
        // the keyboard.
        self.covered = self.is_covered(window, cx);
        self.waiting = self.covered || !window.is_visible();
        if self.waiting {
            if let Some(live) = &self.live {
                live.web.load("about:blank").ok();
            }
            return;
        }
        window.focus(&self.page, cx);
        // A running build looks at all of this again when it ends.
        if self.building {
            return;
        }
        let kind = self.kind(cx);
        if self.live.as_ref().is_none_or(|live| live.kind != kind) {
            self.live = None;
            self.build(kind, window, cx);
            return;
        }
        let address = match &self.video {
            _ if self.signing_in => rules::SIGN_IN.to_owned(),
            Some(video) if is_video_id(&video.id) => format!(
                "https://{}/index.html?video={}&load={}&autoplay={}&hl={}&scale={}&app={}",
                rules::HOST,
                video.id,
                self.load,
                u8::from(self.autoplay),
                Lang::get(cx).code(),
                window.scale_factor(),
                env!("CARGO_PKG_VERSION"),
            ),
            _ => return self.give_up(window, cx),
        };
        let Some(live) = &self.live else { return };
        if live.web.load(&address).is_err() {
            return self.give_up(window, cx);
        }
        if window.is_window_active() && self.page.is_focused(window) {
            live.web.focus();
        }
        if !self.signing_in {
            self._late = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PATIENCE).await;
                this.update(cx, |this, cx| {
                    this.problem.get_or_insert(Problem::Slow);
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    fn build(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let (Ok(parent), Some(folder)) = (
            raw_window_handle::HasWindowHandle::window_handle(window),
            folder(),
        ) else {
            return self.give_up(window, cx);
        };
        let parent = parent.as_raw();
        self.building = true;
        cx.spawn_in(window, async move |this, cx| {
            let (sender, events) = async_channel::unbounded();
            // Here, between updates, nothing is borrowed: starting WebView2 runs
            // the message loop, and with it other tasks of the app.
            let web = Web::build(parent, kind, &folder, sender);
            this.update_in(cx, |this, window, cx| {
                this.building = false;
                if this.closed {
                    return;
                }
                let Ok(web) = web else {
                    return this.give_up(window, cx);
                };
                this.live = Some(Live {
                    kind,
                    web,
                    placed: Cell::default(),
                    shown: Cell::new(true),
                    _events: cx.spawn_in(window, async move |this, cx| {
                        while let Ok(event) = events.recv().await {
                            let alive = this
                                .update_in(cx, |this, window, cx| this.event(event, window, cx));
                            if alive.is_err() {
                                break;
                            }
                        }
                    }),
                });
                this.start(window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// The player cannot work: the video goes to the browser.
    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shut(window, cx);
        let video = self
            .video
            .take()
            .filter(|_| !self.signing_in && self.autoplay);
        cx.emit(PlayerEvent::Failed(video));
    }

    fn event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Page(load, message) if load == self.load && !self.signing_in => {
                self.message(message, window, cx)
            }
            Event::Page(..) => {}
            Event::Link(address) => cx.open_url(&address),
            // The button, when the window already is through the F key: to YouTube
            // it is not, so the button comes here to leave.
            Event::FullScreen(true) if self.full_screen => {
                if let Some(live) = &self.live {
                    live.web.leave_full_screen();
                }
            }
            Event::FullScreen(on) => self.follow_full_screen(on, window, cx),
            Event::FullScreenKey => self.follow_full_screen(!self.full_screen, window, cx),
            Event::Host(host) => {
                self.host = host.into();
                cx.notify();
            }
            Event::Refused => {
                self.problem = Some(Problem::OnlyGoogle);
                cx.notify();
            }
            Event::SignedIn => {
                if self.signing_in {
                    // First, so that the next load already counts on the session.
                    self.state
                        .update(cx, |state, cx| state.sign_in_finished(cx));
                    self.end_sign_in(window, cx);
                }
            }
            // Hiding the control also says this, when a dialog or a menu has just
            // taken the focus: the keyboard is theirs.
            Event::GotFocus | Event::FocusLeft { .. } if self.is_covered(window, cx) => {
                if let Some(live) = &self.live
                    && window.is_window_active()
                {
                    live.web.release_focus();
                }
            }
            Event::GotFocus => window.focus(&self.page, cx),
            Event::FocusLeft { backwards } => {
                window.focus(&self.page, cx);
                if backwards {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            }
            // Nothing else of the app is seen.
            Event::Key(key) if self.full_screen => {
                if key == "escape" {
                    self.follow_full_screen(false, window, cx);
                }
            }
            Event::Key(key) => {
                window.focus(&self.page, cx);
                // Later: what the key does can need this player.
                window.defer(cx, move |window, cx| {
                    if let Ok(key) = Keystroke::parse(key) {
                        window.dispatch_keystroke(key, cx);
                    }
                });
            }
            Event::Crashed => {
                self.live = None;
                self._late = None;
                self.set_full_screen(false, window, cx);
                self.problem = Some(Problem::Stopped);
                cx.notify();
            }
        }
    }

    fn message(&mut self, message: Message, window: &mut Window, cx: &mut Context<Self>) {
        // A media key can start the video again while nobody sees it.
        let unseen = message == Message::State(PLAYING)
            && (!window.is_visible() || self.is_covered(window, cx));
        if (self.pause.heard(message) || unseen)
            && let Some(live) = &self.live
        {
            live.web.pause();
        }
        match message {
            Message::Ready => {
                self._late = None;
                if self.problem == Some(Problem::Slow) {
                    self.problem = None;
                }
            }
            Message::Error(code) => {
                self._late = None;
                self.problem = Some(Problem::CannotPlay(code));
            }
            Message::State(_) | Message::AutoplayBlocked => return,
        }
        cx.notify();
    }

    fn follow_full_screen(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.set_full_screen(on, window, cx);
        // YouTube's controls wait for the pointer to move before they hide.
        self._nudge = Some(cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(SETTLED).await;
            cx.update(|window, _| {
                if window.is_window_active() {
                    web::nudge_pointer();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// Changes run later but in order, so this compares with the last one asked
    /// for and not with the window, which may not have got there yet.
    fn set_full_screen(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.full_screen != on {
            self.full_screen = on;
            window.toggle_fullscreen();
            if !on {
                cx.emit(PlayerEvent::LeftFullScreen);
            }
        }
    }

    /// Back to the video that was open, without starting it, or to the feed.
    fn end_sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.signing_in = false;
        self.autoplay = false;
        if self.video.is_some() {
            self.start(window, cx);
        } else {
            cx.emit(PlayerEvent::Closed);
        }
    }

    fn open_in_browser(&mut self, cx: &mut Context<Self>) {
        self.pause();
        if let Some(video) = &self.video {
            cx.open_url(&video.url());
        }
    }

    /// Whether something of the app needs the place of the page. The control is
    /// above everything gpui draws, so it has to go away. `Shell` holds back the
    /// notifications of full screen.
    fn is_covered(&self, window: &mut Window, cx: &mut App) -> bool {
        window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
            || crate::sidebar::menu_is_open(window)
            || (!self.full_screen
                && !window.notifications(cx).is_empty()
                && !self.fits_beside_notifications(window, cx))
    }

    fn notification_space(cx: &App) -> Pixels {
        let settings = &cx.theme().notification;
        settings.width + settings.margins.left + settings.margins.right
    }

    fn fits_beside_notifications(&self, window: &Window, cx: &App) -> bool {
        let sidebar = px(crate::sidebar::width(self.state.read(cx).compact_sidebar));
        window.viewport_size().width - sidebar - Self::notification_space(cx) >= SMALLEST
    }

    fn render_bar(&self, lang: Lang, cx: &mut Context<Self>) -> Div {
        let problem = self.problem.map(|problem| match problem {
            Problem::Slow => SharedString::from(lang.player_slow()),
            // The owner does not allow it, or the video is gone.
            Problem::CannotPlay(100 | 101 | 150) => lang.player_cannot_play().into(),
            Problem::CannotPlay(code) => format!("{} ({code})", lang.player_cannot_play()).into(),
            Problem::Stopped => lang.player_stopped().into(),
            Problem::OnlyGoogle => lang.sign_in_only_google().into(),
        });
        let back = Button::new("player-back")
            .ghost()
            .flex_shrink_0()
            .icon(IconName::ArrowLeft)
            .label(lang.player_back())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PlayerEvent::Closed)));
        let button = if self.signing_in {
            Button::new("cancel-sign-in")
                .label(lang.cancel())
                .on_click(cx.listener(|this, _, window, cx| this.end_sign_in(window, cx)))
        } else {
            Button::new("open-in-browser")
                .icon(IconName::ExternalLink)
                .label(lang.open_in_browser())
                .map(|button| {
                    if self.problem.is_some() {
                        button.primary()
                    } else {
                        button.outline()
                    }
                })
                .on_click(cx.listener(|this, _, _, cx| this.open_in_browser(cx)))
        };
        div()
            .h_flex()
            .items_center()
            .flex_shrink_0()
            .gap_3()
            .px_4()
            .py_2()
            .when(!self.signing_in, |bar| bar.child(back))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    // YouTube shows the title of the video itself.
                    .when(self.signing_in, |this| {
                        this.child(
                            div()
                                .id("player-title")
                                .test_support()
                                .role(Role::Heading)
                                .aria_label(lang.sign_in_title())
                                .font_semibold()
                                .truncate()
                                .child(lang.sign_in_title()),
                        )
                        .child(
                            div()
                                .id("player-host")
                                .test_support()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .truncate()
                                // The end of a host is the part that says whose it is.
                                .text_ellipsis_start()
                                .child(self.host.clone()),
                        )
                    })
                    .children(problem.map(|problem| {
                        div()
                            .id("player-problem")
                            .test_support()
                            .aria_label(problem.clone())
                            .text_sm()
                            .text_color(cx.theme().danger)
                            .child(problem)
                    })),
            )
            .when(!self.signing_in && !self.state.read(cx).signed_in, |bar| {
                bar.child(
                    Button::new("player-sign-in")
                        .ghost()
                        .flex_shrink_0()
                        .label(lang.sign_in_short())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |state, cx| state.sign_in(cx))
                        })),
                )
            })
            .child(button.flex_shrink_0())
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let covered = self.is_covered(window, cx);
        if covered && !self.covered {
            self.pause();
        }
        self.covered = covered;
        if self.waiting && !covered && window.is_visible() {
            cx.defer_in(window, |this, window, cx| {
                if this.waiting && !this.closed {
                    this.start(window, cx);
                }
            });
        }
        let beside = !self.full_screen
            && !window.notifications(cx).is_empty()
            && self.fits_beside_notifications(window, cx);
        let player = cx.entity();
        let lang = Lang::get(cx);
        // Seen only while the page is out of the way.
        let picture = self
            .video
            .as_ref()
            .filter(|_| !self.signing_in)
            .map(|video| {
                img(video.thumbnail_url())
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Contain)
            });
        div()
            .id("player")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .v_flex()
            // Nothing may be drawn over the player, so it makes room.
            .when(beside, |this| this.pr(Self::notification_space(cx)))
            .when(!self.full_screen, |this| {
                this.child(self.render_bar(lang, cx))
            })
            .child(
                div()
                    .id("player-page")
                    .test_support()
                    .track_focus(&self.page)
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(black())
                    .children(picture)
                    .child(
                        canvas(
                            move |bounds, window, cx| {
                                let this = player.read(cx);
                                let Some(live) = &this.live else { return };
                                let scale = window.scale_factor();
                                let size = bounds.size;
                                let zoom = (live.kind != Kind::SignIn).then(|| {
                                    // On the whole screen, as YouTube would do it.
                                    if this.full_screen {
                                        return 1.;
                                    }
                                    rules::zoom(
                                        f32::from(size.width) * scale,
                                        f32::from(size.height) * scale,
                                    )
                                });
                                let place = Some((bounds, scale, zoom));
                                if live.placed.replace(place) != place {
                                    live.web.place(bounds, scale, zoom);
                                }
                                if live.shown.replace(!covered) == covered {
                                    live.web.set_visible(!covered);
                                    // A notification took it without moving the app's focus.
                                    if !covered
                                        && window.is_window_active()
                                        && this.page.is_focused(window)
                                    {
                                        live.web.focus();
                                    }
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
    }
}
