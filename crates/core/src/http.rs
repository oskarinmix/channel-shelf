//! The one door to the network, so tests can replace it.

use crate::{Error, Result};
use std::time::Duration;

pub const USER_AGENT: &str = concat!("ChannelShelf/", env!("CARGO_PKG_VERSION"));

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }

    /// Turns a failed status into an error.
    pub fn ok(self) -> Result<Self> {
        match self.status {
            200..=299 => Ok(self),
            404 => Err(Error::NotFound),
            status => Err(Error::Http(status)),
        }
    }
}

pub trait Http: Send + Sync {
    /// Any HTTP status is a success here; only transport failures are errors.
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response>;
}

#[derive(Clone)]
pub struct Client(ureq::Agent);

impl Client {
    pub fn new() -> Self {
        Self(
            ureq::Agent::config_builder()
                .user_agent(USER_AGENT)
                .timeout_global(Some(Duration::from_secs(20)))
                .http_status_as_error(false)
                .build()
                .new_agent(),
        )
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for Client {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response> {
        let mut request = self.0.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let network = |error: ureq::Error| Error::Network(error.to_string());
        let mut response = request.call().map_err(network)?;
        Ok(Response {
            status: response.status().as_u16(),
            body: response.body_mut().read_to_vec().map_err(network)?,
        })
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Answers from a closure and records every requested URL.
    pub struct FakeHttp<F> {
        answer: F,
        pub requests: Mutex<Vec<String>>,
    }

    impl<F: Fn(&str) -> (u16, String) + Send + Sync> FakeHttp<F> {
        pub fn new(answer: F) -> Self {
            Self {
                answer,
                requests: Mutex::default(),
            }
        }
    }

    impl<F: Fn(&str) -> (u16, String) + Send + Sync> Http for FakeHttp<F> {
        fn get(&self, url: &str, _: &[(&str, &str)]) -> Result<Response> {
            self.requests.lock().unwrap().push(url.to_owned());
            let (status, body) = (self.answer)(url);
            Ok(Response {
                status,
                body: body.into_bytes(),
            })
        }
    }
}
