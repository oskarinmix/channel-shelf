<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
    <img src="assets/brand/logo-light.svg" alt="Channel Shelf" width="380">
  </picture>
</h1>

Channel Shelf is a desktop app for Windows, macOS and Linux that sorts YouTube channels into lists and shows one feed per list. Open "Rust" and you only see videos from the Rust channels you picked.

No account, no telemetry, no server. Your lists live in a file on your computer.

## What it does

- Groups channels into categories and lists, such as Programming → Rust. A channel can be in several lists.
- Moves and copies channels between lists: drag them (hold Ctrl, or Option on macOS, to copy), use Ctrl+X, Ctrl+C and Ctrl+V (Cmd on macOS), or right-click.
- Adds channels from an `@handle`, a channel link or a video link, or imports your subscriptions from Google Takeout.
- Shows videos, Shorts and live streams in one feed, sorted by newest, oldest, most viewed or trending (views per day over the last 30 days).
- Opens videos in your browser and remembers what you watched. You can also hide videos or save them for later.
- Exports lists to a file you can share, and imports lists from other people.
- Speaks English and Spanish, with light and dark themes.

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

The app works as soon as you install it. It reads the public RSS feeds YouTube offers for each channel, which hold the latest 15 items of each type plus the most popular ones. "Most viewed" and "oldest" therefore rank the videos the app knows about, not everything a channel ever published.

You can add your own free [YouTube Data API key](https://developers.google.com/youtube/v3/getting-started) in Settings. It adds:

- each channel's full history
- video length
- channel search by name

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
