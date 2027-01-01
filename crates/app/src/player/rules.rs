//! What the player may load and how it answers the page. No window needed.

use url::Url;

/// The bundle identifier in lower case: how YouTube wants desktop apps to
/// introduce themselves. Without it the player refuses with error 153.
pub const HOST: &str = "io.github.oskarinmix.channelshelf";

pub const SIGN_IN: &str =
    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/";

/// From https://www.google.com/supported_domains, read on 2026-12-31. Signing in
/// passes through the account page of the user's country.
const GOOGLE_COUNTRIES: &str = "ad ae al am as at az ba be bf bg bi bj bs bt by ca cat cd cf cg ch ci \
    cl cm cn co.ao co.bw co.ck co.cr co.id co.il co.in co.jp co.ke co.kr co.ls co.ma co.mz co.nz co.th \
    co.tz co.ug co.uk co.uz co.ve co.vi co.za co.zm co.zw com.af com.ag com.ar com.au com.bd com.bh \
    com.bn com.bo com.br com.bz com.co com.cu com.cy com.do com.ec com.eg com.et com.fj com.gh com.gi \
    com.gt com.hk com.jm com.kh com.kw com.lb com.ly com.mm com.mt com.mx com.my com.na com.ng com.ni \
    com.np com.om com.pa com.pe com.pg com.ph com.pk com.pr com.py com.qa com.sa com.sb com.sg com.sl \
    com.sv com.tj com.tr com.tw com.ua com.uy com.vc com.vn cv cz de dj dk dm dz ee es fi fm fr ga ge \
    gg gl gm gr gy hn hr ht hu ie im iq is it je jo kg ki kz la li lk lt lu lv md me mg mk ml mn mu mv \
    mw ne nl no nr nu pl pn ps pt ro rs ru rw sc se sh si sk sm sn so sr st td tg tl tm tn to tt vu ws";

/// A plain `https` address: no user, no password, no port.
fn https(address: &str) -> Option<Url> {
    let url = Url::parse(address).ok()?;
    let plain = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none();
    plain.then_some(url)
}

/// Our own page, the only one the player shows.
pub fn is_ours(address: &str) -> bool {
    https(address).is_some_and(|url| url.host_str() == Some(HOST))
}

/// An address that can be handed to the browser.
pub fn can_leave(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| url.scheme() == "https")
}

/// The host to show to someone about to type a password.
pub fn host(address: &str) -> String {
    Url::parse(address)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Pages of Google and YouTube that take part in signing in.
pub fn can_sign_in(address: &str) -> bool {
    let Some(url) = https(address) else {
        return false;
    };
    match url.host_str().unwrap_or_default() {
        "accounts.google.com"
        | "accounts.youtube.com"
        | "consent.google.com"
        | "consent.youtube.com"
        | "gds.google.com"
        | "myaccount.google.com"
        | "www.youtube.com" => true,
        host => host
            .strip_prefix("accounts.google.")
            .is_some_and(|country| GOOGLE_COUNTRIES.split(' ').any(|known| known == country)),
    }
}

/// Where Google sends the user once signed in.
pub fn is_signed_in(address: &str) -> bool {
    https(address).is_some_and(|url| url.host_str() == Some("www.youtube.com") && url.path() == "/")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    Ready,
    State(i32),
    Error(i32),
    AutoplayBlocked,
}

impl Message {
    /// The number of the load that sent it, and the message.
    pub fn parse(text: &str) -> Option<(u64, Self)> {
        let (load, message) = text.split_once(' ')?;
        let message = match message.split_once(' ') {
            None if message == "ready" => Self::Ready,
            None if message == "blocked" => Self::AutoplayBlocked,
            Some(("state", state)) => Self::State(state.parse().ok()?),
            Some(("error", code)) => Self::Error(code.parse().ok()?),
            _ => return None,
        };
        Some((load.parse().ok()?, message))
    }
}

const ENDED: i32 = 0;
pub const PLAYING: i32 = 1;
const PAUSED: i32 = 2;
const BUFFERING: i32 = 3;

/// A pause asked while the video loads would be lost, so it is asked again
/// until the player obeys, and then forgotten: the next press of play counts.
pub struct Pause {
    wanted: bool,
    /// Nothing will play until the user says so.
    quiet: bool,
}

impl Pause {
    pub fn new(autoplay: bool) -> Self {
        Self {
            wanted: false,
            quiet: !autoplay,
        }
    }

    /// Whether to tell the page now.
    pub fn ask(&mut self) -> bool {
        self.wanted = !self.quiet;
        self.wanted
    }

    /// Whether to tell the page again after this message.
    pub fn heard(&mut self, message: Message) -> bool {
        match message {
            Message::Ready => self.wanted,
            Message::State(state @ (PLAYING | BUFFERING)) => {
                self.quiet = false;
                self.wanted && state == PLAYING
            }
            Message::State(ENDED | PAUSED) | Message::AutoplayBlocked | Message::Error(_) => {
                *self = Self {
                    wanted: false,
                    quiet: true,
                };
                false
            }
            Message::State(_) => false,
        }
    }
}

/// How much to zoom the page in, for a player of this size in real pixels, so
/// that YouTube sees one wide enough for 1080p.
pub fn zoom(width: f32, height: f32) -> f64 {
    let video = f64::from(width.min(height * 16. / 9.));
    // In steps, so that resizing the window does not change it all the time.
    ((1920. / video * 4.).ceil() / 4.).clamp(1., 4.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_page_is_ours() {
        assert!(is_ours(&format!("https://{HOST}/index.html?video=x")));
        for address in [
            format!("http://{HOST}/"),
            format!("https://{HOST}.evil.example/"),
            format!("https://{HOST}:8443/"),
            format!("https://{HOST}@evil.example/"),
            format!("https://x@{HOST}/"),
            "https://www.youtube.com/".into(),
            "about:blank".into(),
            String::new(),
        ] {
            assert!(!is_ours(&address), "{address}");
        }
    }

    #[test]
    fn sign_in_stays_on_google_and_youtube() {
        for address in [
            SIGN_IN,
            "https://accounts.google.com/v3/signin/identifier?continue=https://evil.example",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://accounts.google.es/accounts/SetSID",
            "https://accounts.google.com.mx/accounts/SetSID",
            "https://accounts.google.co.uk/accounts/SetSID",
            "https://ACCOUNTS.google.com/",
            "https://www.youtube.com/signin?next=/",
        ] {
            assert!(can_sign_in(address), "{address}");
        }
        for address in [
            "http://accounts.google.com/",
            "https://accounts.google.com:444/",
            "https://accounts.google.com@evil.example/",
            "https://accounts.google.com.evil.example/",
            "https://accounts.google.evil/",
            "https://accounts.google./",
            "https://accounts-google.com/",
            "https://аccounts.google.com/", // Cyrillic а
            "https://sites.google.com/",
            "https://google.com/",
            "https://login.company.example/saml",
            "file:///C:/x",
            "javascript:alert(1)",
        ] {
            assert!(!can_sign_in(address), "{address}");
        }
    }

    #[test]
    fn signing_in_ends_at_the_home_page() {
        assert!(is_signed_in("https://www.youtube.com/"));
        assert!(is_signed_in("https://www.youtube.com/?themeRefresh=1"));
        for address in [
            "https://www.youtube.com/signin?x=1",
            "https://accounts.google.com/",
            "https://www.youtube.com.evil.example/",
            "http://www.youtube.com/",
        ] {
            assert!(!is_signed_in(address), "{address}");
        }
    }

    #[test]
    fn a_disguised_host_is_shown_as_it_is() {
        assert_eq!(host("https://accounts.google.com/x"), "accounts.google.com");
        assert_eq!(
            host("https://accounts.google.com@evil.example/"),
            "evil.example"
        );
        assert!(host("https://аccounts.google.com/").starts_with("xn--"));
        assert_eq!(host("about:blank"), "");
    }

    #[test]
    fn only_web_pages_leave_for_the_browser() {
        assert!(can_leave("https://www.youtube.com/watch?v=x&t=3"));
        for address in ["http://a.example/", "file:///C:/", "ms-settings:", "x", ""] {
            assert!(!can_leave(address), "{address}");
        }
    }

    #[test]
    fn page_messages() {
        assert_eq!(Message::parse("7 ready"), Some((7, Message::Ready)));
        assert_eq!(Message::parse("7 state -1"), Some((7, Message::State(-1))));
        assert_eq!(
            Message::parse("7 error 150"),
            Some((7, Message::Error(150)))
        );
        assert_eq!(
            Message::parse("7 blocked"),
            Some((7, Message::AutoplayBlocked))
        );
        for text in [
            "",
            "ready",
            "null ready",
            "-1 ready",
            "7",
            "7 ready 1",
            "7 state",
            "7 state x",
            "7 state 1 2",
            "7 other",
        ] {
            assert_eq!(Message::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_pause_asked_while_loading_is_not_lost() {
        let mut pause = Pause::new(true);
        assert!(pause.ask());
        assert!(pause.heard(Message::Ready));
        assert!(!pause.heard(Message::State(3)));
        assert!(pause.heard(Message::State(PLAYING)));
        assert!(!pause.heard(Message::State(PAUSED)));
        // The user presses play.
        assert!(!pause.heard(Message::State(PLAYING)));
    }

    #[test]
    fn pausing_what_is_already_quiet_leaves_nothing_behind() {
        for quiet in [
            Message::State(PAUSED),
            Message::State(ENDED),
            Message::AutoplayBlocked,
        ] {
            let mut pause = Pause::new(true);
            pause.heard(quiet);
            assert!(!pause.ask(), "{quiet:?}");
            assert!(!pause.heard(Message::State(PLAYING)), "{quiet:?}");
            assert!(pause.ask(), "{quiet:?}");
        }
    }

    #[test]
    fn a_video_that_waits_for_the_user_is_already_quiet() {
        let mut pause = Pause::new(false);
        assert!(!pause.ask());
        assert!(!pause.heard(Message::Ready));
        assert!(!pause.heard(Message::State(-1)));
        assert!(!pause.heard(Message::State(BUFFERING)));
        assert!(pause.ask());
    }

    #[test]
    fn a_small_player_looks_wide_enough_for_1080p() {
        assert_eq!(zoom(1920., 1080.), 1.);
        assert_eq!(zoom(3440., 1440.), 1.);
        assert_eq!(zoom(1044., 772.), 2.);
        // As wide, but the height leaves bars at the sides.
        assert_eq!(zoom(1920., 540.), 2.);
        assert_eq!(zoom(200., 200.), 4.);
        assert_eq!(zoom(0., 0.), 4.);
    }
}
