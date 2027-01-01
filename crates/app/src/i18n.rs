//! Interface language. Every string is a method, so a missing translation does
//! not compile. Add strings to the files in `i18n/`.

mod dialogs;
// Only Windows has the player.
#[cfg_attr(not(windows), allow(dead_code))]
mod player;
mod shell;

use gpui_kit::{App, Global};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Es,
}

impl Global for Lang {}

impl Lang {
    /// The language in use: `Lang::get(cx).add_channels()`.
    pub fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    /// Uses this language from now on, also for the kit's own texts.
    pub fn apply(self, cx: &mut App) {
        cx.set_global(self);
        gpui_kit::component::set_locale(self.code());
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    pub fn from_code(code: &str) -> Self {
        if code.starts_with("es") {
            Self::Es
        } else {
            Self::En
        }
    }
}

/// `name: "English", "Español";`
macro_rules! strings {
    ($($name:ident: $en:literal, $es:literal;)*) => {
        impl crate::i18n::Lang {
            $(pub fn $name(self) -> &'static str {
                match self {
                    Self::En => $en,
                    Self::Es => $es,
                }
            })*
        }
    };
}
pub(crate) use strings;
