//! Storage, YouTube sources and feed logic for Channel Shelf.
//!
//! Everything here is synchronous and free of UI types; the application decides
//! which thread to run it on.

pub mod error;
pub mod feed;
pub mod http;
pub mod model;
pub mod share;
pub mod store;
pub mod sync;
pub mod youtube;

pub use error::{Error, Result};
pub use model::*;
pub use store::Store;

/// Current time as Unix seconds.
pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}
