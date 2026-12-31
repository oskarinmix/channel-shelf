//! Plain data shared by the store, the sources and the UI.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoKind {
    Video,
    Short,
    Live,
}

impl VideoKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Short => "short",
            Self::Live => "live",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "short" => Self::Short,
            "live" => Self::Live,
            _ => Self::Video,
        }
    }
}

/// A channel as described by a source, before it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelInfo {
    pub id: String,
    pub title: String,
    pub handle: Option<String>,
    pub avatar_url: Option<String>,
}

/// A video as described by a source, before it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub published_at: i64,
    /// `None` when the source cannot tell; a stored kind is then kept.
    pub kind: Option<VideoKind>,
    pub views: Option<u64>,
    pub duration: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub title: String,
    pub handle: Option<String>,
    pub avatar_url: Option<String>,
    pub favorite_at: Option<i64>,
    /// Names of its tags, ordered.
    pub tags: Vec<String>,
}

/// A tag with how many channels and videos carry it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub channels: usize,
    pub videos: usize,
}

/// What a tag is put on, by ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagTarget {
    Channel(String),
    Video(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub id: i64,
    pub name: String,
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub lists: Vec<List>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    All,
    Category(i64),
    List(i64),
    Channel(String),
    /// The combined feed of the favourite channels.
    FavoriteChannels,
    /// The videos marked as favourite.
    FavoriteVideos,
    /// Tagged videos and the videos of tagged channels.
    Tag(i64),
    WatchLater,
    Watched,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    All,
    Videos,
    Shorts,
    Live,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Newest,
    Oldest,
    MostViewed,
    Trending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedQuery {
    pub scope: Scope,
    pub tab: Tab,
    pub sort: Sort,
    pub search: String,
    pub hide_watched: bool,
}

impl FeedQuery {
    pub fn new(scope: Scope) -> Self {
        Self {
            scope,
            tab: Tab::default(),
            sort: Sort::default(),
            search: String::new(),
            hide_watched: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub channel_id: String,
    pub channel_title: String,
    pub published_at: i64,
    pub kind: VideoKind,
    pub views: Option<u64>,
    /// When `views` was last read from YouTube.
    pub views_at: i64,
    pub duration: Option<u32>,
    pub watched_at: Option<i64>,
    pub hidden_at: Option<i64>,
    pub later_at: Option<i64>,
    pub favorite_at: Option<i64>,
    /// Names of its own tags, ordered.
    pub tags: Vec<String>,
    /// Names of its channel's tags, ordered.
    pub channel_tags: Vec<String>,
}

impl Video {
    pub fn url(&self) -> String {
        match self.kind {
            VideoKind::Short => format!("https://www.youtube.com/shorts/{}", self.id),
            _ => format!("https://www.youtube.com/watch?v={}", self.id),
        }
    }

    pub fn thumbnail_url(&self) -> String {
        format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", self.id)
    }
}

/// `UC` followed by 22 URL-safe base64 characters.
pub fn is_channel_id(text: &str) -> bool {
    text.len() == 24 && text.starts_with("UC") && is_url_safe(text)
}

pub fn is_video_id(text: &str) -> bool {
    text.len() == 11 && is_url_safe(text)
}

fn is_url_safe(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Keeps an avatar only when Google serves it, so that data from a page or a
/// file can never make the app contact another host.
pub fn trusted_avatar(text: &str) -> Option<String> {
    let url = url::Url::parse(text).ok()?;
    let host = url.host_str()?;
    let trusted = ["ggpht.com", "googleusercontent.com", "ytimg.com"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
    (url.scheme() == "https" && trusted).then(|| url.into())
}
