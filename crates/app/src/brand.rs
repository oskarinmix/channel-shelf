//! The visual identity: colours, font and symbol. See `docs/brand.md`.

use anyhow::Context as _;
use gpui_kit::{
    assets::AllAssets,
    component::{ActiveTheme, Theme, ThemeRegistry, button::ButtonCustomVariant},
    *,
};
use std::borrow::Cow;

const SYMBOL: &str = "brand/symbol.svg";
const YOUTUBE_LIGHT: &str = "brand/developed-with-youtube-light.png";
const YOUTUBE_DARK: &str = "brand/developed-with-youtube-dark.png";
const THEME: &str = include_str!("../../../assets/theme.json");

/// The kit's icons plus our symbol and YouTube's logo.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let ours: &[u8] = match path {
            SYMBOL => include_bytes!("../../../assets/brand/symbol.svg"),
            YOUTUBE_LIGHT => {
                include_bytes!("../../../assets/brand/developed-with-youtube-light.png")
            }
            YOUTUBE_DARK => include_bytes!("../../../assets/brand/developed-with-youtube-dark.png"),
            _ => return AllAssets.load(path),
        };
        Ok(Some(Cow::Borrowed(ours)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

/// Registers the font and both themes. Call it before the first window opens.
pub fn init(cx: &mut App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/Manrope_400Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!("../../../assets/fonts/Manrope_700Bold.ttf")),
    ])?;
    let registry = ThemeRegistry::global_mut(cx);
    registry.load_themes_from_str(THEME)?;
    let find = |name| registry.themes().get(name).cloned().context(name);
    let light = find("Channel Shelf Light")?;
    let dark = find("Channel Shelf Dark")?;
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
    Ok(())
}

/// The TV on its shelf, in one flat colour.
pub fn symbol(size: Pixels, color: Hsla) -> Svg {
    svg()
        .path(SYMBOL)
        .size(size)
        .flex_shrink_0()
        .text_color(color)
}

/// YouTube's own logo, which its rules ask for next to what comes from it, with
/// a link. `light` is the one for dark backgrounds. Keep its shape and colour.
pub fn youtube(light: bool, cx: &App) -> impl IntoElement + use<> {
    const LABEL: &str = "Developed with YouTube";
    let ring = cx.theme().ring;
    div()
        .id("developed-with-youtube")
        .test_support()
        .role(Role::Link)
        .aria_label(LABEL)
        .focusable()
        .tab_stop(true)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |style| style.border_color(ring))
        .flex_shrink_0()
        .cursor_pointer()
        .on_click(|_, _, cx| cx.open_url("https://www.youtube.com"))
        // 20 px is the least that YouTube allows.
        .child(
            img(if light { YOUTUBE_LIGHT } else { YOUTUBE_DARK })
                .w(px(163.))
                .h(px(20.)),
        )
}

/// A quiet button for the sidebar, which is dark in both themes.
pub fn sidebar_button(cx: &App) -> ButtonCustomVariant {
    let theme = cx.theme();
    ButtonCustomVariant::new(cx)
        .foreground(theme.sidebar_foreground)
        .hover(theme.sidebar_accent)
        .active(theme.sidebar_accent)
}

#[cfg(test)]
mod tests {
    use super::THEME;
    use gpui_kit::component::ThemeSet;

    #[test]
    fn theme_file_has_both_modes() {
        let set: ThemeSet = serde_json::from_str(THEME).unwrap();
        let modes: Vec<_> = set
            .themes
            .iter()
            .map(|theme| theme.mode.is_dark())
            .collect();
        assert_eq!(modes, [false, true]);
    }
}
