//! Reading YouTube: input parsing, RSS feeds, channel pages and the Data API.

pub(crate) mod api;
mod input;
mod page;
pub(crate) mod rss;

use crate::{http::Http, *};

/// What the user pasted, before it is resolved to a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelRef {
    Id(String),
    /// Without the leading `@`.
    Handle(String),
    /// A video of the channel.
    Video(String),
    /// Legacy `/user/name` or `/c/name` path, kept as `user/name` or `c/name`.
    Legacy(String),
}

/// Splits pasted text on whitespace, commas and semicolons and parses each piece.
/// Duplicates are dropped. An unusable piece yields `Error::BadInput(piece)`.
pub fn parse_inputs(text: &str) -> Vec<Result<ChannelRef>> {
    input::parse_inputs(text)
}

pub fn resolve(
    http: &dyn Http,
    reference: &ChannelRef,
    api_key: Option<&str>,
) -> Result<ChannelInfo> {
    if let Some(key) = api_key {
        match api::resolve(http, reference, key) {
            Ok(Some(channel)) => return Ok(channel),
            Ok(None) | Err(Error::Quota | Error::InvalidKey) => {}
            Err(error) => return Err(error),
        }
    }
    page::resolve(http, reference)
}

/// Up to 10 channels matching a name. Needs a key.
pub fn search_channels(http: &dyn Http, query: &str, api_key: &str) -> Result<Vec<ChannelInfo>> {
    api::search(http, query, api_key)
}

/// Cheap request that tells whether a key works.
pub fn check_key(http: &dyn Http, api_key: &str) -> Result<()> {
    api::check(http, api_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::fake::FakeHttp;

    const ID: &str = "UCsBjURrPoezykLs9EqgamOA";

    #[test]
    fn a_key_problem_falls_back_to_the_public_page() {
        for reason in ["quotaExceeded", "keyInvalid"] {
            let http = FakeHttp::new(|url| {
                if url.contains("googleapis") {
                    (403, api::tests::error_body(reason, ""))
                } else {
                    (200, rss::tests::feed(&[]))
                }
            });
            let info = resolve(&http, &ChannelRef::Id(ID.into()), Some("k")).unwrap();
            assert_eq!(info.title, "The channel", "{reason}");
            assert_eq!(http.requests.lock().unwrap().len(), 2);
        }
    }

    #[test]
    fn other_api_errors_are_returned() {
        let http = FakeHttp::new(|_| (500, String::new()));
        assert!(matches!(
            resolve(&http, &ChannelRef::Id(ID.into()), Some("k")),
            Err(Error::Http(500))
        ));
        assert_eq!(http.requests.lock().unwrap().len(), 1);
    }
}
