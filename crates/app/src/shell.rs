use crate::{
    dialogs,
    i18n::Lang,
    images::LruImageCache,
    state::{AppState, StateEvent, ThemeChoice},
    transfer::{self, ChannelRef},
};
use channel_shelf_core::{Error, Scope, Sort, Tab, Video, store::Transfer, sync::RefreshReport};
use gpui_kit::{
    base::AutoScroll,
    component::{
        ActiveTheme, StyledExt, WindowExt,
        input::{InputEvent, InputState},
        notification::Notification,
    },
    *,
};
use std::{cell::RefCell, collections::HashSet, rc::Rc, sync::Arc, time::Duration};

actions!(
    channel_shelf,
    [
        FocusSearch,
        RefreshFeed,
        AddChannels,
        ClearSearch,
        PageUp,
        PageDown
    ]
);

const KEY_CONTEXT: &str = "ChannelShelf";

pub fn bind_keys(cx: &mut App) {
    let (find, refresh, add) = if cfg!(target_os = "macos") {
        ("cmd-f", "cmd-r", "cmd-n")
    } else {
        ("ctrl-f", "ctrl-r", "ctrl-n")
    };
    cx.bind_keys([
        KeyBinding::new(find, FocusSearch, Some(KEY_CONTEXT)),
        KeyBinding::new(refresh, RefreshFeed, Some(KEY_CONTEXT)),
        KeyBinding::new("f5", RefreshFeed, Some(KEY_CONTEXT)),
        KeyBinding::new(add, AddChannels, Some(KEY_CONTEXT)),
        KeyBinding::new("escape", ClearSearch, Some(KEY_CONTEXT)),
        KeyBinding::new("pageup", PageUp, Some(KEY_CONTEXT)),
        KeyBinding::new("pagedown", PageDown, Some(KEY_CONTEXT)),
    ]);
    transfer::bind_keys(cx);
}

pub struct Shell {
    pub(crate) state: Entity<AppState>,
    pub(crate) search: Entity<InputState>,
    pub(crate) grid_scroll: UniformListScrollHandle,
    /// The last thing focused in the grid, to scroll only when focus moves.
    pub(crate) grid_focus: Rc<RefCell<Option<WeakFocusHandle>>>,
    pub(crate) sidebar_scroll: ScrollHandle,
    pub(crate) collapsed_categories: HashSet<i64>,
    pub(crate) collapsed_lists: HashSet<i64>,
    pub(crate) channel_title: Option<String>,
    /// The channel cut or copied in the sidebar. Not the system clipboard.
    pub(crate) clipboard: Option<(ChannelRef, Transfer)>,
    pub(crate) drag_scroll: AutoScroll,
    /// Keep the previous feed out of sight until the new scope is loaded.
    pub(crate) previous_scope_feed: Option<Arc<Vec<Video>>>,
    focus: FocusHandle,
    pub(crate) images: Entity<LruImageCache>,
    /// Apart from the thumbnails: the sidebar draws every avatar on each frame.
    pub(crate) avatars: Entity<LruImageCache>,
    search_task: Option<Task<()>>,
    api_error_notified: bool,
    _subscriptions: [Subscription; 6],
}

impl Shell {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        state.read(cx).theme.apply(window, cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let placeholder = Lang::get(cx).search_videos();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscriptions = [
            cx.observe_in(&state, window, Self::state_changed),
            cx.subscribe_in(&state, window, |this, _, event, window, cx| {
                this.state_event(event, window, cx)
            }),
            cx.subscribe_in(&search, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.schedule_search(cx);
                }
            }),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.state.read(cx).theme == ThemeChoice::System {
                    ThemeChoice::System.apply(window, cx);
                }
            }),
            cx.observe_global_in::<Lang>(window, |this, window, cx| {
                let placeholder = Lang::get(cx).search_videos();
                this.search.update(cx, |search, cx| {
                    search.set_placeholder(placeholder, window, cx)
                });
                cx.notify();
            }),
            cx.on_focus_lost(window, |this, window, cx| {
                // Virtualization and mark changes can remove the focused card.
                if !window.has_active_dialog(cx) && !window.has_active_sheet(cx) {
                    let target = window
                        .focus_lost_restore_target(cx)
                        .unwrap_or_else(|| this.focus.clone());
                    window.focus(&target, cx);
                }
            }),
        ];
        Self {
            state,
            search,
            grid_scroll: UniformListScrollHandle::new(),
            grid_focus: Rc::default(),
            sidebar_scroll: ScrollHandle::new(),
            collapsed_categories: HashSet::new(),
            collapsed_lists: HashSet::new(),
            channel_title: None,
            clipboard: None,
            drag_scroll: AutoScroll::default(),
            previous_scope_feed: None,
            focus,
            images: LruImageCache::new(220, cx),
            avatars: LruImageCache::new(220, cx),
            search_task: None,
            api_error_notified: false,
            _subscriptions: subscriptions,
        }
    }

    fn state_changed(
        &mut self,
        entity: Entity<AppState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = entity.read(cx);
        if self
            .previous_scope_feed
            .as_ref()
            .is_some_and(|before| !Arc::ptr_eq(before, &state.videos))
        {
            self.previous_scope_feed = None;
        }
        if state.loaded && self.previous_scope_feed.is_none() {
            let missing_scope = match state.query.scope {
                Scope::Category(id) => !state.library.iter().any(|category| category.id == id),
                Scope::List(id) => !state
                    .library
                    .iter()
                    .flat_map(|category| &category.lists)
                    .any(|list| list.id == id),
                // Its saved videos may still be worth showing.
                Scope::Channel(ref id) => {
                    let query = &state.query;
                    state.videos.is_empty()
                        && state.shown_query == *query
                        && query.search.is_empty()
                        && query.tab == Tab::All
                        && query.sort != Sort::Trending
                        && !query.hide_watched
                        && !state
                            .library
                            .iter()
                            .flat_map(|category| &category.lists)
                            .flat_map(|list| &list.channels)
                            .any(|channel| channel.id == *id)
                }
                _ => false,
            };
            let avatars = state
                .library
                .iter()
                .flat_map(|category| &category.lists)
                .flat_map(|list| &list.channels)
                .filter_map(|channel| channel.avatar_url.as_deref())
                .collect::<HashSet<_>>()
                .len();
            self.avatars.update(cx, |cache, _| cache.reserve(avatars));
            if missing_scope {
                self.select_scope(Scope::All, None, window, cx);
            }
        }
        cx.notify();
    }

    fn state_event(&mut self, event: &StateEvent, window: &mut Window, cx: &mut Context<Self>) {
        let lang = Lang::get(cx);
        match event {
            StateEvent::Failed(error) => {
                window.push_notification(Notification::error(dialogs::error_text(error, cx)), cx);
            }
            StateEvent::Transferred {
                transfer,
                channel,
                list,
                result,
            } => {
                let names = (channel.as_ref(), list.as_str());
                let notification = self.transfer_notification(*transfer, names, result, cx);
                window.push_notification(notification, cx);
            }
            StateEvent::Refreshed { report, manual } => {
                if *manual {
                    window.push_notification(self.refresh_notification(report, cx), cx);
                }
                let notified = self.api_error_notified;
                self.api_error_notified = report.api_error.is_some();
                if let Some(error) = &report.api_error
                    && (*manual || !notified)
                {
                    window.push_notification(
                        Notification::warning(dialogs::error_text(error, cx))
                            .title(lang.api_refresh_issue()),
                        cx,
                    );
                }
            }
        }
    }

    fn refresh_notification(&self, report: &RefreshReport, cx: &App) -> Notification {
        let lang = Lang::get(cx);
        let count = lang.new_video_count(report.new_videos);
        let Some(first) = report.failures.first() else {
            return Notification::info(count).title(lang.refresh_finished());
        };
        let reason = dialogs::error_text(&first.error, cx);
        let mut names: Vec<&str> = Vec::new();
        for failure in &report.failures {
            if !names.contains(&failure.channel.as_str()) {
                names.push(&failure.channel);
            }
        }
        let channels = self
            .state
            .read(cx)
            .library
            .iter()
            .flat_map(|category| &category.lists)
            .flat_map(|list| &list.channels)
            .map(|channel| &channel.id)
            .collect::<HashSet<_>>()
            .len();
        // Without a connection, naming every channel says nothing more.
        let offline = report
            .failures
            .iter()
            .all(|failure| matches!(failure.error, Error::Network(_)));
        if offline && report.new_videos == 0 && names.len() >= channels {
            return Notification::error(reason);
        }
        Notification::warning(format!(
            "{count}\n{}\n{reason}",
            lang.failed_channels(&names)
        ))
        .title(lang.refresh_finished())
        .autohide(false)
    }

    pub(crate) fn select_scope(
        &mut self,
        scope: Scope,
        channel_title: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.read(cx).query.scope == scope {
            return;
        }
        self.channel_title = channel_title;
        self.previous_scope_feed = Some(self.state.read(cx).videos.clone());
        self.reset_search_input(window, cx);
        self.scroll_to_top();
        self.state.update(cx, |state, cx| {
            state.update_query(
                |query| {
                    query.scope = scope;
                    query.search.clear();
                },
                cx,
            )
        });
    }

    pub(crate) fn add_channels(&self, window: &mut Window, cx: &mut App) {
        let list = match self.state.read(cx).query.scope {
            Scope::List(id) => Some(id),
            _ => None,
        };
        dialogs::add_channels(&self.state, list, window, cx);
    }

    pub(crate) fn new_list(&self, window: &mut Window, cx: &mut App) {
        let category = match self.state.read(cx).query.scope {
            Scope::Category(id) => Some(id),
            Scope::List(id) => self
                .state
                .read(cx)
                .library
                .iter()
                .find(|category| category.lists.iter().any(|list| list.id == id))
                .map(|category| category.id),
            _ => None,
        };
        dialogs::new_list(&self.state, category, window, cx);
    }

    pub(crate) fn refresh(&self, cx: &mut App) {
        self.state.update(cx, |state, cx| state.refresh(true, cx));
    }

    pub(crate) fn scroll_to_top(&self) {
        self.grid_scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(0.)));
    }

    /// Moves the grid by a number of screens; infinity goes to an end.
    fn scroll_screens(&self, screens: f32, cx: &mut Context<Self>) {
        let handle = self.grid_scroll.0.borrow().base_handle.clone();
        let end = handle.max_offset().y.max(px(0.));
        let from = -handle.offset().y;
        let to = if screens.is_infinite() {
            if screens > 0. { end } else { px(0.) }
        } else {
            (from + handle.bounds().size.height * screens).clamp(px(0.), end)
        };
        handle.set_offset(point(px(0.), -to));
        cx.notify();
    }

    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        let search = self.search.read(cx).value().trim().to_owned();
        if search == self.state.read(cx).query.search {
            self.search_task = None;
        } else {
            self.search_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                this.update(cx, |this, cx| {
                    this.scroll_to_top();
                    this.state.update(cx, |state, cx| {
                        state.update_query(|query| query.search = search, cx)
                    });
                })
                .ok();
            }));
        }
        cx.notify();
    }

    fn reset_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_task = None;
        if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }
    }

    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_search_input(window, cx);
        self.scroll_to_top();
        self.state.update(cx, |state, cx| {
            state.update_query(|query| query.search.clear(), cx)
        });
        cx.notify();
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .image_cache(self.images.clone())
            .id("channel-shelf")
            .test_support()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .h_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search
                    .update(cx, |search, cx| search.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &RefreshFeed, _, cx| this.refresh(cx)))
            .on_action(
                cx.listener(|this, _: &AddChannels, window, cx| this.add_channels(window, cx)),
            )
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.scroll_screens(-0.9, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.scroll_screens(0.9, cx)))
            // Not bindings: those would take the keys from the tab bar.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "home" => this.scroll_screens(f32::NEG_INFINITY, cx),
                    "end" => this.scroll_screens(f32::INFINITY, cx),
                    _ => {}
                }
            }))
            .on_action(cx.listener(|this, _: &ClearSearch, window, cx| {
                let searching = !this.search.read(cx).value().is_empty()
                    || !this.state.read(cx).query.search.is_empty();
                // Escape in a search with text is about that text, not the cut.
                let in_search = this.search.focus_handle(cx).is_focused(window);
                if !(searching && in_search) && this.cancel_cut(cx) {
                    return;
                }
                if !searching {
                    cx.propagate();
                } else {
                    this.clear_search(window, cx);
                }
            }))
            .child(self.sidebar(window, cx))
            .child(self.feed_view(window, cx))
    }
}
