# Architecture

`crates/core` (no UI): storage, YouTube sources, feed logic, import/export. Synchronous.
`crates/app`: the GPUI application. Uses `core` through `AppState` only.

```text
 UI views and dialogs -> AppState (crates/app/src/state.rs) -> core::Store (SQLite)
                                                            -> core::sync -> core::youtube -> http::Http
```

## Rules

- Slow work (SQLite, network, files) never runs on the UI thread: use `AppState::background` or `AppState::change`.
- All network access in core goes through `http::Http`; tests use `http::fake::FakeHttp`. Tests never use the real network.
- Data from the network, files and the clipboard is untrusted: validate IDs with `is_channel_id` / `is_video_id`, accept avatars only through `trusted_avatar`, no `unwrap` on it.
- The API key goes in the `X-Goog-Api-Key` header, never in a URL, a log, an error or an export.
- Every visible string is a method on `Lang` with English and Spanish text.
- Comments explain why, not what. No dead code, no speculative abstractions.

## Player

`player.rs` decides where a video opens; `player/view.rs` is the view that `Shell` shows instead of the feed;
`player/web.rs` wraps WebView2; `player/rules.rs` has everything that can be tested without a window. Only Windows
compiles the last three.

- Create the WebView2 control on the UI thread but with the app not borrowed: it runs the message loop, and
  another gpui task inside a borrow panics. Close it before its window.
- WebView2's handlers only send an `Event` through a channel; they never touch gpui.
  The one for full screen also answers the F key by itself: see the design.
- The player works without an API key, so nothing tells it whether a video is made for kids. That leaves one of
  YouTube's rules unmet, by decision of the owner: see the design before distributing it more widely.
- The page comes from `https://io.github.oskarinmix.channelshelf`, mapped to a folder with only that page, because
  YouTube's script can read whatever is there. Without that identity YouTube answers with error 153.
- WebView2 is above everything gpui draws. Anything that needs its place (dialogs, menus, notifications) must hide
  it or take room from it: see `Player::is_covered`. YouTube does not allow drawing over the player anyway. Never touch its ads, links or branding, and never pretend to be another browser.
- The app never reads cookies or anything of the account. Sign-in pages get no script and cannot send messages.
- gpui's full screen is an asynchronous toggle: compare with what was last asked for, not with the window.
- YouTube's F key breaks its own controls, and its quality follows the player's size in real pixels. The player
  works around both: see "Full screen" and "Quality" in the design.
- The page is one stop in the app's focus order; WebView2's own focus follows it.

## Feed semantics

- A channel is followed when it is in at least one list or is a favourite. Only followed channels are refreshed.
- `All`: followed channels. `Category` / `List`: member channels, each video once. `Channel`: that channel.
- `FavoriteChannels`: channels marked as favourite, in a list or not.
- `Tag`: videos with the tag plus videos of channels with the tag, each once.
- Hidden videos are left out of those feeds. `hide_watched` also applies only there.
- `FavoriteVideos`, `WatchLater`, `Watched` and `Hidden` show marked videos even if their channel is no longer followed.
- `Watched`: the 100 most recently watched, latest first; ignores `sort`.
- Tab and search apply everywhere. For `Watched`, the 100 limit is applied before them.
- Sorting and search live in `core::feed`. Every word must match the title, the channel or a tag of the video or its
  channel. A word starting with `#` only matches the start of a tag name: `#rust` finds "Rust" and "Rust async".
- Tag names are unique ignoring case and accents, lose a leading `#`, and disappear when nothing uses them.
- A mark is watched, hidden, watch later, favourite or having a tag of its own.
- When a channel stops being followed, its videos that have a mark are kept and the rest deleted; the channel row
  stays, with its tags, while such videos exist.
- Favourites and tags are personal: they go in a full backup, never in an export of lists.

## Sources

Without a key, per channel (feed URL `https://www.youtube.com/feeds/videos.xml?...`, 15 entries each):

| Query | Kind | When |
|---|---|---|
| `playlist_id=UULF<id without UC>` | Video | every refresh |
| `playlist_id=UUSH...` | Short | every refresh |
| `playlist_id=UULV...` | Live | every refresh |
| `playlist_id=UULP...` / `UUPS...` | popular Video / Short | at most once a day (`popular_at`) |
| `channel_id=UC...` | unknown; Short when the link has `/shorts/` | fallback when `UULF` did not answer 200 |

A 404 on a typed feed means the channel has none of that kind; it is not a failure. A channel fails only when nothing
could be read. The `yt:channelId` element can lack the `UC` prefix, so use the requested ID, never the feed's.

Observed facts: `@handle` pages carry `<link rel="canonical" href="https://www.youtube.com/channel/UC...">`, `og:title`
and `og:image`. `https://www.youtube.com/oembed?format=json&url=<video url>` returns `author_name` and `author_url`.

With a key (YouTube Data API v3, 1 unit per call, 50 items per page, 10,000 units a day):
RSS still brings the news. The API adds, per channel once (`history_at`), the full upload history from the playlists
`UULF`, `UUSH`, `UULV` (falling back to `UU` with unknown kind when `UULF` is not found), then details
(`videos.list`, 50 IDs per call) for `videos_needing_details`. When an RSS `UULF` feed brings 15 entries and all are
new to a channel whose history was already read, uploads were missed: clear `history_at` so it is read again.
API data must not be kept over 30 days without a refresh. `purge_stale_api_data` deletes the unmarked videos that RSS
has not brought again since the API was last read, and clears the durations and view counts of the rest.

## Working in parallel on this checkout

Four agents edit this checkout at once. Edit only the files you own. Public signatures in `core` and `state.rs` are
contracts: if one must change, stop and say so in your report instead of changing it. If a file you do not own is
briefly broken, wait 30 seconds and retry. Do not run `cargo fmt` on the workspace: use `rustfmt --edition 2024 <your files>`.
Do not commit, push, delete `target`, or install anything. Use only the target directory you were given.
Keep each command under about a minute where possible.
