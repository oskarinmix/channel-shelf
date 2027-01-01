//! Application state. Owns the store and runs every slow call off the UI thread.

use crate::{
    i18n::Lang,
    player::{self, Conditions, Deletion, Notice, OpenIn, Route, Target},
    transfer::ChannelRef,
};
use channel_shelf_core::{
    self as core, Category, Channel, FeedQuery, Result, Scope, Sort, Store, Tag, Video,
    http::Client, store::Transfer, sync::RefreshReport,
};
use gpui_kit::{component::ThemeMode, *};
use std::{sync::Arc, time::Duration};

const REFRESH_EVERY: Duration = Duration::from_secs(30 * 60);

pub mod keys {
    pub const API_KEY: &str = "api_key";
    pub const LANGUAGE: &str = "language";
    pub const THEME: &str = "theme";
    pub const SORT: &str = "sort";
    pub const HIDE_WATCHED: &str = "hide_watched";
    pub const COMPACT_SIDEBAR: &str = "compact_sidebar";
    pub const OPEN_IN: &str = "open_in";
    /// The version of our terms that was accepted.
    pub const PLAYER_TERMS: &str = "player_terms";
    /// A sign-in ended well once. Says nothing about the session now.
    pub const PLAYER_SIGNED_IN: &str = "player_signed_in";
    /// The player's data has to be deleted before the player is used again.
    pub const PLAYER_DELETE: &str = "player_delete";
}

/// `System` follows the operating system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn apply(self, window: &mut Window, cx: &mut App) {
        let mode = match self {
            Self::System => window.appearance().into(),
            Self::Light => ThemeMode::Light,
            Self::Dark => ThemeMode::Dark,
        };
        component::Theme::change(mode, Some(window), cx);
    }
}

/// Things the window should tell the user about.
pub enum StateEvent {
    /// A refresh finished. `manual` when the user asked for it.
    Refreshed {
        report: RefreshReport,
        manual: bool,
    },
    Failed(core::Error),
    /// A move or copy between lists ended; `Ok(false)` when it changed nothing.
    Transferred {
        transfer: Transfer,
        channel: SharedString,
        list: String,
        result: Result<bool>,
    },
    Player(Notice),
    ShowPlayer(Target),
    PausePlayer,
    ClosePlayer,
    /// This video can play in the app once the user accepts the terms.
    AskTerms(Video),
}

pub struct AppState {
    pub store: Arc<Store>,
    pub http: Arc<Client>,
    pub library: Arc<Vec<Category>>,
    /// Ordered by name. Some may be in no list, so not in `library`.
    pub favorites: Arc<Vec<Channel>>,
    /// Ordered by name.
    pub tags: Arc<Vec<Tag>>,
    pub query: FeedQuery,
    pub videos: Arc<Vec<Video>>,
    /// The query `videos` answers; behind `query` while a reload runs.
    pub shown_query: FeedQuery,
    /// False until the first feed arrives.
    pub loaded: bool,
    /// `(done, total)` channels while a refresh runs.
    pub refreshing: Option<(usize, usize)>,
    /// Another refresh was requested while one was running; holds its `manual`.
    refresh_again: Option<bool>,
    pub theme: ThemeChoice,
    /// The sidebar shows only icons.
    pub compact_sidebar: bool,
    pub api_key: Option<String>,
    pub open_in: OpenIn,
    pub terms_accepted: bool,
    /// Only decides how the player loads; the session may have ended since.
    pub signed_in: bool,
    pub deletion: Deletion,
    feed_task: Option<Task<()>>,
    _timer: Task<()>,
}

impl EventEmitter<StateEvent> for AppState {}

impl AppState {
    /// Reads settings and the library, then starts the first refresh and the timer.
    pub fn new(store: Store, cx: &mut Context<Self>) -> Self {
        let setting = |key: &str| store.setting(key).ok().flatten();
        let lang = setting(keys::LANGUAGE)
            .or_else(sys_locale::get_locale)
            .map(|code| Lang::from_code(&code))
            .unwrap_or_default();
        lang.apply(cx);

        let mut query = FeedQuery::new(Scope::All);
        query.sort = match setting(keys::SORT).as_deref() {
            Some("oldest") => Sort::Oldest,
            Some("most_viewed") => Sort::MostViewed,
            Some("trending") => Sort::Trending,
            _ => Sort::Newest,
        };
        query.hide_watched = setting(keys::HIDE_WATCHED).as_deref() == Some("1");
        let theme = ThemeChoice::from_code(&setting(keys::THEME).unwrap_or_default());
        let compact_sidebar = setting(keys::COMPACT_SIDEBAR).is_some();
        let api_key = setting(keys::API_KEY);
        let open_in = OpenIn::from_code(&setting(keys::OPEN_IN).unwrap_or_default());
        let terms_accepted = setting(keys::PLAYER_TERMS).as_deref() == Some(player::TERMS_VERSION);
        let signed_in = setting(keys::PLAYER_SIGNED_IN).is_some();
        let delete = setting(keys::PLAYER_DELETE).is_some();

        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_EVERY).await;
                if this.update(cx, |this, cx| this.refresh(false, cx)).is_err() {
                    break;
                }
            }
        });

        let mut this = Self {
            store: Arc::new(store),
            http: Arc::new(Client::new()),
            library: Arc::default(),
            favorites: Arc::default(),
            tags: Arc::default(),
            shown_query: query.clone(),
            query,
            videos: Arc::default(),
            loaded: false,
            refreshing: None,
            refresh_again: None,
            theme,
            compact_sidebar,
            api_key,
            open_in,
            terms_accepted,
            signed_in,
            deletion: Deletion::None,
            feed_task: None,
            _timer: timer,
        };
        this.reload(cx);
        this.refresh(false, cx);
        if delete {
            this.delete_player_data(false, cx);
        }
        this
    }

    /// Runs `work` on a background thread with the store and the HTTP client.
    pub fn background<T, F>(&self, work: F) -> impl Future<Output = T> + Send + use<T, F>
    where
        T: Send + 'static,
        F: FnOnce(&Store, &Client) -> T + Send + 'static,
    {
        let (store, http) = (self.store.clone(), self.http.clone());
        blocking::unblock(move || work(&store, &http))
    }

    /// Runs a store change in the background, then reloads. Errors are emitted.
    pub fn change(
        &mut self,
        work: impl FnOnce(&Store) -> Result<()> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.change_then(
            work,
            |result, cx| {
                if let Err(error) = result {
                    cx.emit(StateEvent::Failed(error));
                }
            },
            cx,
        );
    }

    /// Like `change`, but `done` decides what to tell about the outcome.
    fn change_then<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
        done: impl FnOnce(Result<T>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let work = self.background(move |store, _| work(store));
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                done(result, cx);
                this.reload(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Moves or copies a channel into the list `to`, given with its name.
    pub fn transfer_channel(
        &mut self,
        from: ChannelRef,
        (to, list): (i64, String),
        transfer: Transfer,
        cx: &mut Context<Self>,
    ) {
        let (id, source) = (from.channel, from.list);
        let channel = from.title;
        self.change_then(
            move |store| store.transfer_channel(&id, source, to, transfer),
            move |result, cx| {
                cx.emit(StateEvent::Transferred {
                    transfer,
                    channel,
                    list,
                    result,
                })
            },
            cx,
        );
    }

    /// Re-reads the library and the current feed. A newer call replaces an older one.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let query = self.query.clone();
        let work = self.background(move |store, _| {
            let videos = store.feed(&query, core::now())?;
            let favorites = store.channels_in(&Scope::FavoriteChannels)?;
            Ok::<_, core::Error>((store.library()?, favorites, store.tags()?, videos, query))
        });
        self.feed_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((library, favorites, tags, videos, query)) => {
                        this.library = Arc::new(library);
                        this.favorites = Arc::new(favorites);
                        this.tags = Arc::new(tags);
                        this.videos = Arc::new(videos);
                        this.shown_query = query;
                        this.loaded = true;
                    }
                    Err(error) => cx.emit(StateEvent::Failed(error)),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Edits the query, remembers sort and hide-watched, and reloads.
    pub fn update_query(&mut self, edit: impl FnOnce(&mut FeedQuery), cx: &mut Context<Self>) {
        let before = self.query.clone();
        edit(&mut self.query);
        if self.query == before {
            return;
        }
        if self.query.sort != before.sort {
            let sort = match self.query.sort {
                Sort::Newest => "newest",
                Sort::Oldest => "oldest",
                Sort::MostViewed => "most_viewed",
                Sort::Trending => "trending",
            };
            self.save_setting(keys::SORT, Some(sort.into()), cx);
        }
        if self.query.hide_watched != before.hide_watched {
            let value = self.query.hide_watched.then(|| "1".into());
            self.save_setting(keys::HIDE_WATCHED, value, cx);
        }
        self.reload(cx);
        cx.notify();
    }

    /// Fetches news for every listed channel. While one is running, a single other
    /// follows it, so channels added in the meantime do not wait for the timer.
    pub fn refresh(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.refreshing.is_some() {
            self.refresh_again = Some(manual || self.refresh_again == Some(true));
            return;
        }
        self.refreshing = Some((0, 0));
        cx.notify();

        let progress = Arc::new(std::sync::Mutex::new((0, 0)));
        let api_key = self.usable_key();
        let work = self.background({
            let progress = progress.clone();
            move |store, http| {
                let channels = store.channels_in(&Scope::All)?;
                Ok::<_, core::Error>(core::sync::refresh(
                    http,
                    store,
                    &channels,
                    api_key.as_deref(),
                    core::now(),
                    &|done, total| *progress.lock().unwrap() = (done, total),
                ))
            }
        });
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let now = *progress.lock().unwrap();
                let alive = this.update(cx, |this, cx| {
                    if this.refreshing.is_some_and(|before| before != now) {
                        this.refreshing = Some(now);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            drop(ticker);
            this.update(cx, |this, cx| {
                this.refreshing = None;
                match result {
                    Ok(report) => cx.emit(StateEvent::Refreshed { report, manual }),
                    Err(error) => cx.emit(StateEvent::Failed(error)),
                }
                this.reload(cx);
                if let Some(manual) = this.refresh_again.take() {
                    this.refresh(manual, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A channel in some list or among the favourites.
    pub fn channel(&self, id: &str) -> Option<&Channel> {
        self.library
            .iter()
            .flat_map(|category| &category.lists)
            .flat_map(|list| &list.channels)
            .chain(self.favorites.iter())
            .find(|channel| channel.id == id)
    }

    pub fn set_favorite_channel(&mut self, id: String, on: bool, cx: &mut Context<Self>) {
        self.change(
            move |store| store.set_favorite_channel(&id, on, core::now()),
            cx,
        );
    }

    /// Opens the video where the user wants it, or where it can be.
    pub fn open_video(&mut self, video: &Video, cx: &mut Context<Self>) {
        let route = player::route(Conditions {
            support: player::support(),
            open_in: self.open_in,
            terms_accepted: self.terms_accepted,
            deletion: self.deletion,
        });
        match route {
            Route::Terms => cx.emit(StateEvent::AskTerms(video.clone())),
            // A video that cannot be embedded says so in the player.
            Route::Player => self.play(video.clone(), cx),
            Route::Browser => self.open_in_browser(video, cx),
        }
    }

    fn play(&mut self, video: Video, cx: &mut Context<Self>) {
        self.mark_watched(&video, cx);
        cx.emit(StateEvent::ShowPlayer(Target::Video(Box::new(video))));
    }

    /// Opens the video in the default browser and marks it watched.
    pub fn open_in_browser(&mut self, video: &Video, cx: &mut Context<Self>) {
        cx.emit(StateEvent::PausePlayer);
        cx.open_url(&video.url());
        self.mark_watched(video, cx);
    }

    fn mark_watched(&mut self, video: &Video, cx: &mut Context<Self>) {
        let id = video.id.clone();
        self.change(move |store| store.set_watched(&id, true, core::now()), cx);
    }

    /// The player could not start. `video` is what it should have played.
    pub fn player_failed(&mut self, video: Option<&Video>, cx: &mut Context<Self>) {
        if let Some(video) = video {
            self.open_in_browser(video, cx);
        }
        cx.emit(StateEvent::Player(Notice::CannotStart));
    }

    pub fn set_open_in(&mut self, open_in: OpenIn, cx: &mut Context<Self>) {
        self.open_in = open_in;
        self.save_setting(keys::OPEN_IN, Some(open_in.code().into()), cx);
        cx.notify();
    }

    /// The saved key, once the user has accepted the terms. YouTube does not allow
    /// using its API before that.
    pub fn usable_key(&self) -> Option<String> {
        self.api_key.clone().filter(|_| self.terms_accepted)
    }

    /// A key saved under older terms, or before there were any, is not in use.
    pub fn key_waits_for_terms(&self) -> bool {
        self.api_key.is_some() && !self.terms_accepted
    }

    pub fn accept_terms(&mut self, cx: &mut Context<Self>) {
        let waiting = self.key_waits_for_terms();
        self.terms_accepted = true;
        self.save_setting(keys::PLAYER_TERMS, Some(player::TERMS_VERSION.into()), cx);
        if waiting {
            self.refresh(false, cx);
        }
        cx.notify();
    }

    /// Opens Google's sign-in page in the player.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if self.deletion == Deletion::None {
            cx.emit(StateEvent::ShowPlayer(Target::SignIn));
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn sign_in_finished(&mut self, cx: &mut Context<Self>) {
        self.signed_in = true;
        self.save_setting(keys::PLAYER_SIGNED_IN, Some("1".into()), cx);
        cx.emit(StateEvent::Player(Notice::SignInFinished));
        cx.notify();
    }

    /// Closes the player and deletes its cookies, session and cache. Until that
    /// works, videos open in the browser. `asked` when the user wants to know.
    pub fn delete_player_data(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.deletion == Deletion::Running {
            return;
        }
        self.deletion = Deletion::Running;
        cx.emit(StateEvent::ClosePlayer);
        cx.notify();
        let work = self.background(|store, _| {
            // First, so that closing the app now does not cancel it.
            store.set_setting(keys::PLAYER_DELETE, Some("1"))?;
            let deleted = player::delete_data();
            if deleted {
                store.set_setting(keys::PLAYER_SIGNED_IN, None)?;
                store.set_setting(keys::PLAYER_DELETE, None)?;
            }
            Ok::<_, core::Error>(deleted)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            this.update(cx, |this, cx| {
                let deleted = matches!(result, Ok(true));
                if deleted {
                    this.signed_in = false;
                    this.deletion = Deletion::None;
                } else {
                    this.deletion = Deletion::Pending;
                }
                match result {
                    Err(error) => cx.emit(StateEvent::Failed(error)),
                    Ok(_) if !asked => {}
                    Ok(true) => cx.emit(StateEvent::Player(Notice::DataDeleted)),
                    Ok(false) => cx.emit(StateEvent::Player(Notice::DeletionPending)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save_setting(&self, key: &'static str, value: Option<String>, cx: &mut Context<Self>) {
        let work = self.background(move |store, _| store.set_setting(key, value.as_deref()));
        cx.spawn(async move |this, cx| {
            if let Err(error) = work.await {
                this.update(cx, |_, cx| cx.emit(StateEvent::Failed(error)))
                    .ok();
            }
        })
        .detach();
    }

    pub fn set_language(&mut self, lang: Lang, cx: &mut Context<Self>) {
        lang.apply(cx);
        self.save_setting(keys::LANGUAGE, Some(lang.code().into()), cx);
        cx.refresh_windows();
    }

    pub fn set_theme(&mut self, theme: ThemeChoice, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = theme;
        self.save_setting(keys::THEME, Some(theme.code().into()), cx);
        theme.apply(window, cx);
    }

    pub fn set_compact_sidebar(&mut self, compact: bool, cx: &mut Context<Self>) {
        self.compact_sidebar = compact;
        self.save_setting(keys::COMPACT_SIDEBAR, compact.then(|| "1".into()), cx);
        cx.notify();
    }

    /// Stores or removes the key and refreshes, so its extra data arrives.
    pub fn set_api_key(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        self.api_key = key.clone();
        self.save_setting(keys::API_KEY, key, cx);
        self.refresh(false, cx);
        cx.notify();
    }
}
