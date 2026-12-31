//! The manual update check. Nothing here runs unless the user asks for it.

use channel_shelf_core::{Error, Result, http::Http};

const LATEST: &str = "https://api.github.com/repos/oskarinmix/channel-shelf/releases/latest";
/// The only pages the app agrees to open from a GitHub answer.
const PAGES: &str = "https://github.com/oskarinmix/channel-shelf/";

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    NoReleases,
    UpToDate,
    Available { version: String, url: String },
}

pub fn check(http: &dyn Http) -> Result<Update> {
    let response = http.get(LATEST, &[("Accept", "application/vnd.github+json")])?;
    match response.status {
        404 => Ok(Update::NoReleases),
        200 => read(&response.body, VERSION),
        status => Err(Error::Http(status)),
    }
}

fn read(body: &[u8], current: &str) -> Result<Update> {
    let unexpected = |what: &str| Error::Format(what.into());
    let release: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| unexpected("release is not JSON"))?;
    let tag = release["tag_name"]
        .as_str()
        .ok_or_else(|| unexpected("release has no tag"))?;
    let latest = numbers(tag).ok_or_else(|| unexpected("release tag is not a version"))?;
    if !newer(&latest, &numbers(current).unwrap_or_default()) {
        return Ok(Update::UpToDate);
    }
    let url = release["html_url"]
        .as_str()
        .filter(|url| url.starts_with(PAGES))
        .ok_or_else(|| unexpected("release page is not on the project's GitHub"))?;
    Ok(Update::Available {
        version: tag.trim_start_matches('v').to_owned(),
        url: url.to_owned(),
    })
}

/// `v1.2.3-beta` as `[1, 2, 3]`; `None` when a part is not a number.
fn numbers(version: &str) -> Option<Vec<u64>> {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let release = version.split(['-', '+']).next()?;
    release.split('.').map(|part| part.parse().ok()).collect()
}

fn newer(latest: &[u64], current: &[u64]) -> bool {
    let length = latest.len().max(current.len());
    let part = |version: &[u64], index| version.get(index).copied().unwrap_or(0);
    (0..length)
        .map(|index| (part(latest, index), part(current, index)))
        .find(|(a, b)| a != b)
        .is_some_and(|(a, b)| a > b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_newer(latest: &str, current: &str) -> bool {
        newer(&numbers(latest).unwrap(), &numbers(current).unwrap())
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(numbers("nightly").is_none());
        assert!(numbers("").is_none());
    }

    #[test]
    fn only_project_pages_are_offered() {
        let body = |url: &str| format!(r#"{{"tag_name":"v9.0.0","html_url":"{url}"}}"#);
        let page = "https://github.com/oskarinmix/channel-shelf/releases/tag/v9.0.0";
        assert_eq!(
            read(body(page).as_bytes(), "0.1.0").unwrap(),
            Update::Available {
                version: "9.0.0".into(),
                url: page.into()
            }
        );
        for url in [
            "https://example.com/",
            "https://github.com/oskarinmix/channel-shelf.evil/releases",
            "file:///c:/windows",
        ] {
            assert!(read(body(url).as_bytes(), "0.1.0").is_err(), "{url}");
        }
        assert_eq!(
            read(body("x").as_bytes(), "9.0.0").unwrap(),
            Update::UpToDate
        );
    }
}
