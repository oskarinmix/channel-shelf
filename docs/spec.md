# Channel Shelf v1: product spec

Agreed on 2026-12-31. A local-first desktop app that groups YouTube channels into
lists and shows one combined video feed per list.

## Principles

- Runs on Windows, macOS and Linux.
- Everything is stored locally. No login, no telemetry. The app only contacts YouTube/Google
  hosts, plus GitHub when the user presses "Check for updates".
- Works fully without an API key. A user-supplied YouTube Data API key is optional and
  only adds capabilities. No key is ever embedded in the repository or the binaries.
- Code, docs and default UI are in English. The UI is also available in Spanish.
- MIT license. Not affiliated with YouTube or Google.

## Organisation

- Category -> lists -> channels (for example Programming -> Rust -> channel).
- A channel can belong to any number of lists. A combined feed never repeats a video.
- In the sidebar, a channel can be moved or copied to another list:
  - by dragging it onto a list or one of its channels; holding Ctrl (Option on macOS) at
    the drop copies;
  - with Ctrl+X, Ctrl+C and Ctrl+V (Cmd on macOS) on a focused row; Escape cancels a cut.
    This clipboard is the app's own, not the system's;
  - from the right-click menu (Move to, Cut, Copy, Paste).
- Moving keeps the channel's videos, their marks and its sync state.

## Favourites and tags

- Channels and videos can be marked as favourite. Both are personal and reversible.
- Favourite channels have one combined feed. A favourite channel is followed even when it is
  in no list.
- Favourite videos have their own view, which keeps them even if their channel is no longer
  followed.
- The user's own tags can be put on channels and videos. A tag's feed shows the videos that have
  it and the videos of the channels that have it, each once.
- Tag names are unique ignoring case and accents, and a leading `#` is dropped. A tag that
  nothing uses disappears. Tags can be renamed and deleted.
- A favourite or tagged video is never thrown away when its channel stops being followed.

## Adding channels

- Paste an @handle, a channel link or a video link; several at once is allowed.
- Import subscriptions from a Google Takeout CSV.
- Without a key, a handle is resolved by reading the public channel page once, when the
  channel is added; the channel ID is then stored. With a key, the API resolves it.
- With a key: search channels by name.

## Feed

- Scope: everything, a category, a list, a single channel, the favourite channels or a tag.
  Text search within the scope.
- Search matches titles, channel names and tags. A word starting with `#` matches only the
  start of a tag name.
- Tabs: All / Videos / Shorts / Live. Shorts are included and labelled.
- Sort: newest (default), oldest, most viewed, trending.
- Trending = views per day since publication, only videos published in the last 30 days.
- Refresh on launch, every 30 minutes while open, and with a manual button.

| Source | Provides |
|---|---|
| Public RSS feeds (default) | Title, date, thumbnail, views. 15 entries per feed; several feeds per channel are combined (all, videos, Shorts, live, popular). The per-type feeds are undocumented, so failure must fall back to the plain channel feed. |
| YouTube Data API (optional key) | Full channel history, duration, refreshed view counts |

## Video state (global, not per list)

- Clicking a video opens it in the default browser and marks it watched.
- Watched, hidden and watch later are independent and reversible; each has its own view.
- The feed can hide watched videos.
- Watched history shows the latest 100 videos and can be cleared.

## Sharing and backup

- Export a list, a category or everything as JSON: categories, lists and channels only.
  Never activity, favourites, tags or the API key.
- Import merges without creating duplicates.
- Full backup, including activity, favourites and tags, is a separate action. It also excludes
  the API key.

## Distribution

- GitHub Releases: Windows installer and portable build, macOS .dmg, Linux AppImage and .deb.
- Unsigned in v1. Update checks are manual only.

## Out of scope for v1

Embedded player, notifications, background service, cloud sync, code signing.

## Technology

- Rust, GPUI and GPUI Kit (default backend, not gpui-fast), SQLite.
- Core logic lives in a crate with no UI dependency, so the UI could be replaced.
- Gate: a GPUI prototype must handle 500 remote thumbnails, smooth scrolling and moving
  between monitors on Windows before the full UI is built. Fallback: Tauri 2.
