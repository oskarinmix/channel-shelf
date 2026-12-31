<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
  <img src="assets/brand/logo-light.svg" alt="Channel Shelf" width="420">
</picture>

**Your YouTube channels, sorted into lists, with one feed per list.**

[![CI](https://github.com/oskarinmix/channel-shelf/actions/workflows/ci.yml/badge.svg)](https://github.com/oskarinmix/channel-shelf/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-D4F45B?labelColor=151A1C)](LICENSE)
![Windows, macOS and Linux](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-D4F45B?labelColor=151A1C)
[![Built with Rust and GPUI](https://img.shields.io/badge/built%20with-Rust%20%2B%20GPUI-D4F45B?labelColor=151A1C)](https://gpui.rs)

[Install](#install) · [Features](#features) · [API key](#without-and-with-an-api-key) · [Privacy](#privacy) · [Build](#build-from-source)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/feed-dark.webp">
  <img src="docs/images/feed-light.webp" alt="All videos from every list in one feed, with categories, lists and channels in the sidebar">
</picture>

</div>

YouTube puts all your subscriptions in one long feed. Channel Shelf splits them up: open "Space" and you only see videos from the space channels you picked.

It is a native desktop app with **no account, no telemetry and no server**. Your lists live in a file on your computer.

## Features

### One feed per list

Group channels into categories and lists, such as Science → Space. A channel can be in several lists. Each list, category and channel has its own feed with videos, Shorts and live streams, sorted by newest, oldest, most viewed or trending (views per day over the last 30 days).

<img src="docs/images/list-light.webp" alt="The feed of the list Parks and wildlife, sorted by most viewed, in the light theme">

### Favorites and tags

Star the channels you don't want to miss: *Favorite channels* is one feed with all of them, and a favorite stays even when it is in no list. Star a video to keep it in *Favorite videos*.

Add tags of your own to channels and videos with *Edit tags…*. Pick a tag under *Tags* to see every video that has it or comes from a channel that has it, or type `#` and the start of its name in the search box.

### Drag channels where you want them

<img src="docs/images/drag.gif" alt="Dragging the channel NOAA Ocean Exploration from the list Oceans to the list Earth">

Drop a channel on another list to move it, or hold Ctrl (Option on macOS) to copy it. Cut, copy and paste work too, and so does the right-click menu.

### Add channels in seconds

Paste handles, channel links or video links, one per line. You can also import all your subscriptions from Google Takeout.

<img src="docs/images/add-channels.webp" alt="The Add channels window with a handle and a channel link">

### And also

- **Watch later, watched and hidden:** videos open on YouTube in your browser, and the app remembers the last 100 you watched.
- **Search and filters:** find a video by title, channel or tag, show only Shorts or live streams, or leave out what you already watched.
- **Sharing:** export a list to a file, send it to a friend, and import theirs. Your favorites and tags are never in it.
- **Backup:** save everything, including favorites, tags and the videos you marked, to one file and restore it later.
- **Automatic refresh:** new videos arrive every 30 minutes, or when you press *Refresh*.
- **English and Spanish**, with light and dark themes.

### Keyboard shortcuts

On macOS, use Cmd instead of Ctrl.

| Keys | Action |
|---|---|
| `Ctrl+F` | Search |
| `Ctrl+R` or `F5` | Refresh |
| `Ctrl+N` | Add channels |
| `Ctrl+X`, `Ctrl+C`, `Ctrl+V` | Cut, copy and paste the selected channel |
| `Page Up`, `Page Down`, `Home`, `End` | Move through the feed |
| `Esc` | Clear the search or cancel a cut |

## Install

Download a package from [Releases](https://github.com/oskarinmix/channel-shelf/releases):

| System | File |
|---|---|
| Windows 10 or 11 | `.exe` installer, or the portable `.zip` |
| macOS 12 or later | `.dmg` (`aarch64` for Apple silicon, `x64` for Intel) |
| Linux | `.AppImage` or `.deb` |

The packages are not code-signed yet, so your system will warn you the first time:

- **Windows:** choose *More info*, then *Run anyway*.
- **macOS:** try to open the app once, then go to *System Settings → Privacy & Security* and choose *Open Anyway*.

`SHA256SUMS.txt` in each release lets you check your download.

## Without and with an API key

The app works as soon as you install it. Your own free [YouTube Data API key](https://developers.google.com/youtube/v3/getting-started), added in Settings, gives it more to work with:

| | Without a key | With your key |
|---|---|---|
| Source | Public RSS feeds | RSS feeds and the YouTube Data API |
| Videos per channel | The latest 15 of each type, plus the most popular | The full history |
| Video length | No | Yes |
| Find channels by name | No, use a handle or link | Yes |

Without a key, "most viewed" and "oldest" rank the videos the app knows about, not everything a channel ever published.

The key stays on your computer, stored without encryption in the app's database, and is never included in exports or backups.

## Privacy

Channel Shelf connects to:

- YouTube and Google image servers, to read channels, videos and thumbnails
- Google's API servers, only if you add a key
- GitHub, only when you press *Check for updates*

When you add a channel by handle without an API key, the app reads that channel's public page once to find its ID.

Your data is in one folder:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\ChannelShelf\data` |
| macOS | `~/Library/Application Support/ChannelShelf` |
| Linux | `~/.local/share/channelshelf` |

## Build from source

You need the latest stable [Rust](https://rustup.rs).

- **Windows:** Visual Studio Build Tools with *Desktop development with C++*
- **macOS:** Xcode
- **Debian or Ubuntu:** run `bash .github/install-linux.sh`

```sh
cargo run --release -p channel-shelf
```

See [CONTRIBUTING.md](CONTRIBUTING.md) to work on the code.

## Licence

[MIT](LICENSE). The bundled Manrope font is under the [SIL Open Font License 1.1](assets/fonts/OFL.txt). Channel Shelf is not affiliated with, endorsed by or sponsored by YouTube or Google.

The screenshots show videos from NASA, NOAA, USGS, the U.S. Fish & Wildlife Service, the National Park Service and the U.S. National Archives. They do not imply any endorsement.
