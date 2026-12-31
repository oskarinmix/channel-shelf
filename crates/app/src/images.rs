//! Shared, bounded cache for remote thumbnails and avatars.

use channel_shelf_core::trusted_avatar;
use gpui_kit::{
    http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue},
    *,
};
use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

const USER_AGENT: &str = concat!("ChannelShelf/", env!("CARGO_PKG_VERSION"));

pub struct ImageClient {
    agent: ureq::Agent,
    user_agent: HeaderValue,
}

impl ImageClient {
    pub fn new() -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .user_agent(USER_AGENT)
                .timeout_global(Some(Duration::from_secs(20)))
                .max_redirects(0)
                .build()
                .new_agent(),
            user_agent: HeaderValue::from_static(USER_AGENT),
        }
    }
}

impl HttpClient for ImageClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<Response<AsyncBody>>> + Send + 'static>> {
        let agent = self.agent.clone();
        let uri = request.uri().to_string();
        Box::pin(blocking::unblock(move || {
            let url = trusted_avatar(&uri).ok_or_else(|| anyhow::anyhow!("untrusted image URL"))?;
            let mut response = agent.get(&url).call()?;
            let status = response.status().as_u16();
            let bytes = response
                .body_mut()
                .with_config()
                .limit(4 * 1024 * 1024)
                .read_to_vec()?;
            Ok(Response::builder()
                .status(status)
                .body(AsyncBody::from(bytes))?)
        }))
    }
}

/// A failed download is tried again after this long, so images come back with
/// the connection.
const RETRY_AFTER: Duration = Duration::from_secs(30);

struct Entry {
    used: u64,
    started: Instant,
    item: ImageCacheItem,
}

pub struct LruImageCache {
    capacity: usize,
    clock: u64,
    items: HashMap<u64, Entry>,
}

impl LruImageCache {
    pub fn new(capacity: usize, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            capacity,
            clock: 0,
            items: HashMap::new(),
        })
    }

    /// Makes room for at least `count` images.
    pub fn reserve(&mut self, count: usize) {
        self.capacity = self.capacity.max(count);
    }
}

impl ImageCache for LruImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.clock += 1;
        let key = hash(resource);
        if let Some(entry) = self.items.get_mut(&key) {
            entry.used = self.clock;
            if entry.started.elapsed() > RETRY_AFTER && matches!(entry.item.get(), Some(Err(_))) {
                entry.started = Instant::now();
                entry.item = ImageCacheItem::new(resource, cx);
            }
            return entry.item.use_image(window);
        }
        if self.items.len() >= self.capacity
            && let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| *key)
            && let Some(entry) = self.items.remove(&oldest)
            && let Some(Ok(image)) = entry.item.get()
        {
            cx.drop_image(image, Some(window));
        }
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.items.insert(
            key,
            Entry {
                used: self.clock,
                started: Instant::now(),
                item,
            },
        );
        result
    }
}
