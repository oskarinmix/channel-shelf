# Brand

Channel Shelf shares its visual language with its sibling app, [Altrbox](https://github.com/oskarinmix/altrbox): the same three colours, the same typeface, and a symbol built from the same bold, flat, round-cornered pieces.

## Symbol

A small TV and two books on a shelf: the TV is the channel, the shelf is the list. Keep the gaps between the pieces, and add no gradients, outlines or shadows.

| File | Use |
|---|---|
| `assets/brand/symbol.svg` | Symbol alone. The app tints it |
| `assets/brand/logo-dark.svg`, `logo-light.svg` | Symbol and name, for dark and light backgrounds |
| `assets/brand/icon.svg` | App icon. The PNG, ICO and ICNS files come from it, with a larger symbol at 48 px and below |
| `assets/brand/developed-with-youtube-*.png` | YouTube's logo, not ours: [its rules](https://developers.google.com/youtube/terms/branding-guidelines) ask for it where its content shows. The official files without their margin. At least 20 px tall, free space around, linked to YouTube, never redrawn |

The name is written "Channel Shelf".

## Colour

| Name | Value | Role |
|---|---|---|
| Ink | `#151A1C` | Sidebar in both themes, dark background, text on light |
| Lime | `#D4F45B` | Main actions and what is selected, always with Ink text on it |
| Chalk | `#F4F4ED` | Light background, text on dark |

Lime is a fill. On light backgrounds never use it for text, icons or thin lines: its contrast there is 1.1 to 1. Use the dark green `#416408` instead. Every other colour is in `assets/theme.json`.

## Type

Manrope, 400 for reading and 700 for titles and names, bundled under the SIL Open Font License (`assets/fonts/OFL.txt`).

## Shape

Corners of 10 px on controls and thumbnails, 16 px on large surfaces, full on filter chips.
