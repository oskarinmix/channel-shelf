//! Application state. Owns the store and runs every slow call off the UI thread.

use crate::{i18n::Lang, transfer::ChannelRef};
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
    pub api_key: Option<String>,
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
        let api_key = setting(keys::API_KEY);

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
            api_key,
            feed_task: None,
            _timer: timer,
        };
        this.reload(cx);
        this.refresh(false, cx);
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
        let api_key = self.api_key.clone();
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

    /// Opens the video in the default browser and marks it watched.
    pub fn open_video(&mut self, video: &Video, cx: &mut Context<Self>) {
        cx.open_url(&video.url());
        let id = video.id.clone();
        self.change(move |store| store.set_watched(&id, true, core::now()), cx);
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

    /// Stores or removes the key and refreshes, so its extra data arrives.
    pub fn set_api_key(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        self.api_key = key.clone();
        self.save_setting(keys::API_KEY, key, cx);
        self.refresh(false, cx);
        cx.notify();
    }
}
