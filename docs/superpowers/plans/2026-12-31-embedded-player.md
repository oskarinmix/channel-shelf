# Embedded player implementation plan

> **For agentic workers:** steps use checkbox (`- [ ]`) syntax for tracking. The owner asked to go straight on to the implementation.

**Goal:** Play a video in the main window, in the place of the feed, with YouTube's own player, full screen and optional sign-in, on Windows.

**Architecture:** `AppState::open_video` decides with a pure function between player, terms dialog and browser. The player is a view that `Shell` shows instead of the feed; the native WebView2 is created outside the App borrow and talks to it through a channel. Everything that can be tested without a window is pure code.

**Tech stack:** Rust 2024, gpui-kit 1.2, wry 0.57, webview2-com 0.39, url 2, async-channel 2.

**Spec:** `docs/superpowers/specs/2026-12-31-embedded-player-design.md`

## Global constraints

- The player exists only on Windows; macOS and Linux builds gain no dependency and keep opening the browser.
- No player without accepted terms. It needs no API key (changed by the owner on 2026-12-31).
- The native webview is created on the UI thread, outside the App borrow.
- Page identity: `https://io.github.oskarinmix.channelshelf`. The mapped folder holds only the page.
- Nothing of the app is ever drawn over the player. No `ready` in 15 seconds shows a message.
- Every visible string in English and Spanish. Nothing of the account is read or logged.
- Commits only when the owner asks.

## Review focus

- A double click, or a second card while the first is being checked: one player, the last video.
- Closing the player, or the app, while the webview is still being created: no crash, no sound left behind.
- Minimising while the video loads: it stays paused, and the first press of play afterwards works.
- F pressed twice quickly, or closing in full screen: the window is never stranded.
- A dialog, menu or notification while a video plays: never under the page.
- Deleting the data while another copy of the app plays: refused and retried, never half deleted.

## Files

| File | Responsibility |
|---|---|
| `crates/app/src/player.rs` | Support, routing, page address, deletion, stub for other systems |
| `crates/app/src/player/rules.rs` | Pure: which addresses load, page messages, pause and full screen state |
| `crates/app/src/player/web.rs` | WebView2 through wry; events to an enum |
| `crates/app/src/player/view.rs` | The `Player` view: bar, loading, focus, full screen, sign-in |
| `crates/app/src/shell.rs` | Owns the player; swaps it with the feed |
| `crates/app/src/player/page.html` | The page with the IFrame API |
| `crates/app/src/state.rs` | Settings, `open_video`, `sign_in`, `delete_player_data` |
| `crates/app/src/dialogs/player.rs` | Terms dialog and the Settings section |

## Tasks

### Task 1: Ask YouTube whether a video can be embedded

Built, and removed afterwards: the owner decided that the player needs no API key.

### Task 2: Rules without a window

**Produces** (`player/rules.rs`): `Message::parse(&str) -> Option<(u64, Message)>`; `is_ours(url)`, `can_leave(url)`, `can_sign_in(url)`, `is_signed_in(url)`; `Pause { ask() -> bool, heard(Message) -> bool }`. In `player.rs`: `route(Route inputs) -> Route { Browser, Terms, Player }`.

- [ ] Tests for lookalike hosts (`accounts.google.com.evil.example`, `user@`, other ports, `http`), stale or malformed messages, a pause asked before `ready`, no lasting wish once paused, a player that waits for the user.
- [ ] Implement. `cargo test -p channel-shelf player`.

### Task 3: The view

**Consumes:** tasks 1 and 2. **Produces:** `Player::new(state, target, window, cx)`, `show(target, window, cx)`, `pause()`, `shut(window, cx)`, `is_full_screen()`; `Target { Video(Box<Video>), SignIn }`; `PlayerEvent { Closed, LeftFullScreen, Failed(..) }`.

- [ ] `web.rs`: create with no address, map the host, set the tracking level, attach handlers, and only then load. A failed step is an error.
- [ ] `view.rs`: load, focus, full screen, visibility, 15 second timer, sign-in, close.
- [ ] Gate: 200 openings from a card click in a release build during refreshes. If it crashes, stop and tell the owner.

### Task 4: Wiring and texts

- [ ] `state.rs` keys `open_in`, `player_terms`, `player_signed_in`, `player_delete`; routing; messages for the shell.
- [ ] Terms dialog before the first video, the first sign-in and a new key. Settings section. *Open in browser* in the card menu. Choosing anything in the sidebar leaves the player.

### Task 5: Documents and packaging

- [ ] `PRIVACY.md`, `TERMS.md`, README, `docs/spec.md`, `docs/architecture.md`, `Packager.toml`.

### Task 6: Checks

- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; the same with the player compiled out, as on Linux and macOS.
- [ ] The manual list of the spec, in a release build, and an independent review.
