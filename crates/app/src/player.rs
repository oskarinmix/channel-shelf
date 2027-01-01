//! Watching a video inside the app, on Windows. Everywhere else, and whenever
//! anything is missing, videos open in the browser.

#[cfg(windows)]
mod rules;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod web;

use channel_shelf_core::Video;
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(not(windows))]
pub use absent::Player;
#[cfg(windows)]
pub use view::Player;

/// The version of our privacy policy and terms. Raise it when they change in a
/// way the user must accept again.
pub const TERMS_VERSION: &str = "2026-12-31";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Support {
    Ready,
    /// Windows without the WebView2 runtime.
    NoRuntime,
    No,
}

pub fn support() -> Support {
    #[cfg(windows)]
    return if wry::webview_version().is_ok() {
        Support::Ready
    } else {
        Support::NoRuntime
    };
    #[cfg(not(windows))]
    Support::No
}

/// Where the user wants videos to open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenIn {
    #[default]
    App,
    Browser,
}

impl OpenIn {
    pub fn code(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Browser => "browser",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "browser" => Self::Browser,
            _ => Self::App,
        }
    }
}

/// Deleting the player's data, which fails while something still uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deletion {
    None,
    Running,
    /// Tried again when the app starts.
    Pending,
}

pub struct Conditions {
    pub support: Support,
    pub open_in: OpenIn,
    pub terms_accepted: bool,
    pub deletion: Deletion,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    Browser,
    /// The user has to accept the terms first.
    Terms,
    Player,
}

pub fn route(conditions: Conditions) -> Route {
    let possible = conditions.support == Support::Ready
        && conditions.open_in == OpenIn::App
        && conditions.deletion == Deletion::None;
    if !possible {
        Route::Browser
    } else if conditions.terms_accepted {
        Route::Player
    } else {
        Route::Terms
    }
}

#[derive(Clone)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Target {
    Video(Box<Video>),
    SignIn,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub enum PlayerEvent {
    /// The user wants the feed back.
    Closed,
    LeftFullScreen,
    /// It could not start. With the video it should have played.
    Failed(Option<Box<Video>>),
}

/// What the window tells about the player.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Notice {
    CannotStart,
    SignInFinished,
    DataDeleted,
    DeletionPending,
}

/// Apart from the library: this never goes in a backup and can be deleted whole.
fn folder() -> Option<PathBuf> {
    let data = match std::env::var_os("CHANNEL_SHELF_DATA") {
        Some(directory) => PathBuf::from(directory),
        None => directories::ProjectDirs::from("", "", "ChannelShelf")?
            .data_local_dir()
            .to_owned(),
    };
    Some(data.join("player"))
}

/// Deletes cookies, session and cache. Waits a while for WebView2 to let go of
/// them; false when something still uses them. Blocking.
pub fn delete_data() -> bool {
    let Some(folder) = folder() else { return true };
    (0..40).any(|attempt| {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        delete_profile(&folder).is_ok()
    })
}

fn delete_profile(folder: &Path) -> io::Result<()> {
    let missing_is_fine = |result: io::Result<()>| match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    };
    let (profile, old) = (folder.join("browser"), folder.join("browser-deleted"));
    missing_is_fine(std::fs::remove_dir_all(&old))?;
    // Windows does not rename a folder with open files, so a profile in use, also
    // by another copy of the app, is left whole.
    missing_is_fine(std::fs::rename(&profile, &old))?;
    missing_is_fine(std::fs::remove_dir_all(&old))
}

#[cfg(not(windows))]
mod absent {
    use super::{PlayerEvent, Target};
    use crate::state::AppState;
    use gpui_kit::*;

    /// Never exists here: `support` sends every video to the browser.
    pub enum Player {}

    impl EventEmitter<PlayerEvent> for Player {}

    impl Player {
        pub fn new(_: Entity<AppState>, _: Target, _: &mut Window, _: &mut Context<Self>) -> Self {
            unreachable!("there is no player on this system")
        }
        pub fn show(&mut self, _: Target, _: &mut Window, _: &mut Context<Self>) {
            match *self {}
        }
        pub fn pause(&mut self) {
            match *self {}
        }
        pub fn shut(&mut self, _: &mut Window, _: &mut Context<Self>) {
            match *self {}
        }
        pub fn is_full_screen(&self) -> bool {
            match *self {}
        }
    }

    impl Render for Player {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Empty
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Conditions {
        Conditions {
            support: Support::Ready,
            open_in: OpenIn::App,
            terms_accepted: true,
            deletion: Deletion::None,
        }
    }

    #[test]
    fn the_player_needs_everything() {
        assert_eq!(route(ready()), Route::Player);
        let without = |change: fn(&mut Conditions)| {
            let mut conditions = ready();
            change(&mut conditions);
            route(conditions)
        };
        assert_eq!(without(|c| c.terms_accepted = false), Route::Terms);
        for change in [
            (|c| c.support = Support::No) as fn(&mut Conditions),
            |c| c.support = Support::NoRuntime,
            |c| c.open_in = OpenIn::Browser,
            |c| c.deletion = Deletion::Running,
            |c| c.deletion = Deletion::Pending,
        ] {
            assert_eq!(without(change), Route::Browser);
            // Nobody is asked to accept terms for a player they will not get.
            let mut conditions = ready();
            conditions.terms_accepted = false;
            change(&mut conditions);
            assert_eq!(route(conditions), Route::Browser);
        }
    }

    #[test]
    fn open_in_codes() {
        for open_in in [OpenIn::App, OpenIn::Browser] {
            assert_eq!(OpenIn::from_code(open_in.code()), open_in);
        }
        assert_eq!(OpenIn::from_code("other"), OpenIn::App);
    }

    #[test]
    fn deleting_the_profile() {
        let folder =
            std::env::temp_dir().join(format!("channel-shelf-player-{}", std::process::id()));
        let profile = folder.join("browser");
        std::fs::create_dir_all(profile.join("Default")).unwrap();
        std::fs::create_dir_all(folder.join("page")).unwrap();
        // Left behind by a deletion that was interrupted.
        std::fs::create_dir_all(folder.join("browser-deleted/Default")).unwrap();
        let cookies = profile.join("Default/Cookies");
        std::fs::write(&cookies, "x").unwrap();

        #[cfg(windows)]
        {
            let in_use = std::fs::File::open(&cookies).unwrap();
            assert!(delete_profile(&folder).is_err());
            assert!(cookies.exists());
            drop(in_use);
        }
        delete_profile(&folder).unwrap();
        assert!(!profile.exists() && !folder.join("browser-deleted").exists());
        assert!(folder.join("page").exists());
        delete_profile(&folder).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        // Nothing was ever played.
        delete_profile(&folder).unwrap();
    }
}
