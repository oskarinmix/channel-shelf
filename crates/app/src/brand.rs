//! The visual identity: colours, font and symbol. See `docs/brand.md`.

use anyhow::Context as _;
use gpui_kit::{
    assets::AllAssets,
    component::{ActiveTheme, Theme, ThemeRegistry, button::ButtonCustomVariant},
    *,
};
use std::borrow::Cow;

const SYMBOL: &str = "brand/symbol.svg";
const THEME: &str = include_str!("../../../assets/theme.json");

/// The kit's icons plus our symbol.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == SYMBOL {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../../assets/brand/symbol.svg"
            ))));
        }
        AllAssets.load(path)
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
