# Embedded player: design

Status: approved by the owner on 2026-12-31, after nine independent reviews.

The owner decided that accounts signing in through a company's own site are not supported; that the uninstaller offers to
delete the player data, unticked; and that `PRIVACY.md` and `TERMS.md` are published in the repository,
with GitHub Issues as the contact, once the owner has approved their text.

During the implementation the owner also decided that the video plays **in the main window, in the place
of the feed**, and not in a window of its own as first designed.

After trying it, the owner decided that the player **needs no API key and does not check whether a video is
made for kids**. The user confirms being an adult instead. This leaves one of YouTube's rules unmet: see
"YouTube's rules".

## Intent

Clicking a video opens it in the browser today. The owner has nothing against the browser, but wants
to watch inside Channel Shelf, full screen, with everything YouTube's player offers: subtitles,
seeking, speed, quality and audio language. Signing in with a Google account should be possible and
never required.

## Goals

- A video plays inside the main window, next to the sidebar, with YouTube's own controls.
- Full screen covers the whole monitor and comes back to the same window size.
- Signing in to YouTube is optional. The player then uses that account.
- The browser stays one click away, and can be the default.
- If anything about the player is missing or fails, the video can still be watched in the browser.
- The app keeps working fully without an API key, the player included.

## Non-goals

- Resuming at a position, queues, autoplaying the next video, picture in picture, mini player.
- Comments, recommendations or any other part of the YouTube site.
- Importing subscriptions or likes through Google's OAuth API.
- The player on Linux. It keeps the browser.

## Anti-goals

- Controls of our own on top of YouTube's, or anything that hides, blocks or changes its ads, links
  or branding.
- Pretending to be another browser so that Google accepts the sign-in.
- Extracting streams (yt-dlp, libmpv).
- Reading the account: the app never reads cookies, names, email addresses or passwords.
- A crash or a broken player making the rest of the app worse.

## What was measured

Throwaway prototype on Windows 11, WebView2 147, gpui-kit 1.2.0 with the default backend,
gpui-webview 1.2.0, wry 0.57.4. Debug build.

| Question | Result |
|---|---|
| Audio language, subtitles, speed, quality in the embed | Present in YouTube's menu: 24 audio languages, 17 subtitle tracks and up to 2160p for the video tested |
| Full screen | `fullscreenchange` in our page, then `Window::toggle_fullscreen`: 3440x1440, and back to 1100x720. Tested with the F key, not with the button or Esc |
| `/embed/ID` opened directly with a `Referer` header | **Fails with Error 153** |
| Our page on `https://<app id>` through a WebView2 virtual host, with the IFrame API | Plays. `onReady`, `onStateChange` and `onError` arrive |
| Pause from the app | `player.pauseVideo()` gives state 2 at once |
| Video that refuses embedding, and an ID that does not exist | `onError` 150 for both |
| Short | Plays |
| Google sign-in in the webview | Accepted once, for one account. The session survived a restart |
| Signed-in session inside the embed | Not seen with WebView2's default tracking prevention ("balanced"). Seen with it off. A signed-out control stayed signed out |
| A cookie of youtube.com inside the embed, by tracking prevention level | Seen with none and with **basic**, not with balanced |
| Creating and closing the webview while UI work keeps arriving | 40 of 40 clean, both inside a window callback and outside the App borrow. This does not rule out the crash described under "Creating the webview" |
| Two processes using one profile folder with the same options | Both worked |

Not tested: macOS, Premium benefits, ads, age-restricted videos, live streams, several monitors with
different scaling, release builds, a missing WebView2 runtime.

## Approaches

1. **Official embedded player, with optional sign-in. Chosen by the owner.**
   Everything asked for, on the route YouTube documents for apps. Costs a sign-in flow that Google may
   refuse some day.
2. The same without sign-in. Simpler, but never the owner's account.
3. The full youtube.com page in the window. Sign-in works without changing tracking prevention, but it
   brings the whole site, and YouTube documents no such route for apps.

Rejected early: native playback (against YouTube's terms, breaks often, and gpui 0.3.0 has no video
surface on Windows or Linux).

## What the user sees

### Opening a video

Clicking a card, or pressing Enter on it, opens the video where the rules below say. The player takes
the place of the feed; the sidebar stays. Another video replaces the current one.

The player is used when all of this is true; otherwise the video opens in the browser, as today:

1. The platform has the player and the WebView2 runtime is installed.
2. *Open videos in* is Channel Shelf.
3. The terms were accepted. If that is all that is missing, the dialog below asks.

The video is marked watched when it is handed to the player or to the browser, not before. Closing the
terms dialog leaves it unmarked.

The card menu gains *Open in browser*, which always uses the browser. If the player is open, it pauses.

```text
+----------------+------------------------------------------------+
| Channel Shelf  | <- Back to videos   Sign in  [Open in browser] |  our bar, outside the player
| All videos     +------------------------------------------------+
| Favorites      |                                                |
| Lists          |       YouTube's player, its own controls       |
|  ...           |                                                |
+----------------+------------------------------------------------+
```

- The bar has no title: YouTube's player already shows it. *Sign in* is there until the user signs in.
- *Back to videos*, Escape, or choosing anything in the sidebar goes back to the feed. It is where it was, and
  the keyboard is on the card of the video, if the feed still shows it.
- In full screen only the player is on screen. It starts from YouTube's own button or the F key.
- YouTube chooses the quality. The app makes sure that the size of the player in the window is not a reason for
  less than 1080p.
- Shorts use the same place; YouTube letterboxes them.
- The video pauses when the window cannot be seen: minimised or on another virtual desktop. It does
  not start again by itself. A video still loading at that moment stays paused too.
- WebView2 is above everything the app draws, and YouTube forbids covering the player and playing where
  it cannot be seen. So a dialog or an open menu hides the page and pauses it. A notification gets room
  beside it, or does the same when less than 480 pixels would be left. In full screen, notifications wait
  until it ends. Opening a video closes those on screen. A video opened while something is in its place starts when that goes away.
- While the page has the keyboard, Escape and the app's Ctrl+B, Ctrl+F, Ctrl+N, Ctrl+R and F5 still work. In full
  screen, Escape only leaves it. Google's sign-in pages keep all their keys.
- Going back stops the sound at once.
- *Open in browser* in the bar pauses the player and leaves it open.
- The browser opens by itself only when the player could not start. Once it is on screen, a failure
  shows "This video can't be played here" in the bar and makes *Open in browser* the primary button.

### First time

Before the first video in the app, the first sign-in, or saving a new API key, a dialog asks the user
to confirm being an adult and to agree to our privacy policy and terms. It says that videos come from YouTube, that YouTube, Google
and advertisers can set cookies and show ads, and that using the player means accepting YouTube's Terms
of Service. It links to our two documents, YouTube's Terms and Google's Privacy Policy.

- From a video: *I'm an adult: agree and play*, or *Use the browser*, which saves that choice.
- From sign-in, from a new key, and when the app starts with a saved key but the terms are not accepted: *I'm an
  adult and agree* or *Not now*. Until then the key is not used at all.
- Closing it saves nothing and opens nothing.

### Settings, new section "Player"

- *Open videos in*: **Channel Shelf** | Browser.
- *Sign in to YouTube…*, with the hint that it is optional; that Google can refuse it; that the password
  goes to Google and not to the app; that the session of the whole Google account is stored on this
  computer; and that protection against trackers is lower in the player while signed in.
- *Sign out and delete player data*.

The links to the four documents are in the last section of Settings, on every platform.

Without a WebView2 runtime the section explains that and links to Microsoft's download page. On Linux
and, until it is verified, macOS the section does not exist.

### Signing in

It happens in the place of the player, and stops any video first. The bar shows the whole host of the
page really on screen, and *Cancel*.

- It starts at `https://accounts.google.com` with YouTube as the return address.
- It ends when `https://www.youtube.com/` has loaded successfully after that. The notification says
  "Sign-in finished", because the app does not read the account and cannot promise more.
- Only an exact list of Google and YouTube sign-in hosts can open. Anything else, including a company's
  sign-in page, stays closed and the bar says that this kind of account is not supported here.
- Popups do not open. If the flow needs one, the bar says the same.
- When it ends or is cancelled, the video that was open comes back, paused. If there was none,
  the feed comes back.

*Sign out and delete player data* closes the player and deletes its browser profile. This signs out on
this computer only; the text says that the session can also be ended from the Google account.

## How it works

### Parts

| Part | Does | Knows nothing about |
|---|---|---|
| `player.rs` | Decides between player and browser; deletes the data | WebView2 |
| `player/rules.rs` | Addresses, page messages and pauses, without a window | everything else |
| `player/view.rs` | The view: bar, focus, full screen, visibility, sign-in | the store |
| `player/web.rs` | Builds the two kinds of webview, turns page messages into an enum | the UI |
| `player/page.html` | Our page: IFrame API, reports events | the app |

`Shell` owns the player and shows it in the place of the feed. `AppState` asks for it with events.

`AppState::open_video` stays the single entry point.

### Creating the webview

wry waits for WebView2 by running the Windows message loop. gpui 0.3.0 can then run another task while
the app is already borrowed, and panic. So the native webview is **always created on the UI thread
outside the App borrow** and attached afterwards, checking first that the player
is still wanted. If the crash still shows up in the stability check, stop and come
back to the owner; the fallback is a separate process.

Order, because wry navigates before it returns: create with no address, apply the host mapping and the
tracking level, check that both worked, then navigate. If either fails, the video goes to the browser.

### Our page

Served from `https://io.github.oskarinmix.channelshelf`, the lower-case bundle identifier, which is
the identity YouTube asks desktop apps to send. On Windows that is
`SetVirtualHostNameToFolderMapping` with resource access denied to other origins. The mapped folder
contains **only this page**: YouTube's script runs with the page's rights and could read anything in it.

Each video is a fresh load of the page, with the video ID and a request number in the address. That
makes late messages from the previous video harmless. The ID passes `is_video_id` first. Changing video
leaves full screen.

The page loads `https://www.youtube.com/iframe_api` and creates the player with `playsinline=1`, `hl`
from the app language, `origin`, and `autoplay=1`. The page is not loaded until it can be seen.
It sends only these messages, each after its request number and a space: `ready`,
`state <number>`, `error <number>` and `blocked`. The app accepts them only from our
origin and for the current request. The app asks three things of the page: to pause, to leave full screen
after the F key, and to fit itself to the zoom. It remembers the wish to pause and repeats it on `ready` and on state 1, so a pause during loading is not lost.

### Two kinds of webview, one profile

- **Player**: our page and the message handler. At the top level only our origin and `about:blank` can
  load. Other `https` addresses, in a new window or not, go to the browser when the user clicked
  (`IsUserInitiated`, read from the raw event because wry leaves it out). The rest is dropped.
- **Sign-in**: no scripts of ours, web messages off, the host list above and `about:blank`.

In both: browser shortcuts and the default context menu off, autofill and password saving off,
downloads and permission requests denied, developer tools off in release builds.

Both use the same profile with the same options, and only one exists at a time.

### Profile and tracking prevention

- `player` in the app's **local** data folder (`%LOCALAPPDATA%\ChannelShelf\data`), or inside
  `CHANNEL_SHELF_DATA` when that is set. Inside it, `page` is the mapped folder and `browser` the
  WebView2 profile, never one inside the other. WebView2's default, next to the executable, is never
  used. Portable builds use the same folder.
- Never part of a backup or an export.
- Tracking prevention is WebView2's default for sign-in and for playing signed out. For playing signed
  in it goes down to **Basic**, the strictest level at which the embed sees youtube.com's cookies. Still
  to be confirmed with a real session. WebView2 stores the level in the profile, so it is set every time before
  navigating.

### Deleting the profile

Another copy of the app may be using the profile, and WebView2 keeps it locked for a moment after
closing. So:

- The profile folder is renamed first. Windows refuses that while any process has a file open in it,
  so a profile in use is never half deleted, whichever copy of the app is using it.
- `player_delete` is written first and waited for. Then the webview closes, the app retries the rename
  for a few seconds, deletes, clears `player_signed_in` and last `player_delete`.
- While `player_delete` is set, videos open in the browser, sign-in is disabled and Settings says that
  closing every Channel Shelf window and opening it again finishes the job. It is retried at start.

### Full screen on Windows

WebView2 only fills its own rectangle. WebView2 reports when the page wants full screen and the window follows with
`toggle_fullscreen`, which is asynchronous and only a toggle. Comparing with `is_fullscreen()` right
away reads the old value, so leaving quickly could strand the window. Toggles run in order, so the window
compares with what it last asked for instead.

**The F key.** After it, YouTube's controls stay on screen for good, or never come back, for as long as its
player is in full screen. It is a fault of YouTube's: the same happens in Edge with nothing of ours, and it
does not with its button. So when that key was pressed, the page leaves full screen at once and only the
window stays in it. To YouTube the player is then just large: its F key and its button ask for full screen
again, which here means leaving, and Escape is ours. After each change the pointer moves one pixel, which is
what makes the controls hide.

### Quality

`setPlaybackQuality` does nothing any more: YouTube chooses by connection and by the size of the player in
real pixels, and in the default window that gave 480p. The app zooms the page in (WebView2's `ZoomFactor`)
until the player counts as 1920 pixels wide, and the page scales it down again by the same amount. YouTube sees what it
would see on a dense screen, and its controls keep their size. It still lowers the quality on a slow
connection, and the user can still choose one. In full screen the
size of the screen decides, as on youtube.com.

### Keyboard

The page is one stop of the app's own focus order, and WebView2's focus
follows it both ways: `MoveFocus` when the stop gets the focus, `GotFocus` when the user clicks the page,
`MoveFocusRequested` when Tab leaves it. Going back returns to the card.

### Closing

The webview is closed before its window, which ends the sound at once. Nothing else may keep it alive, so
the player uses wry directly: gpui-webview's element leaves a copy in the last painted frame. The
window closes its player before itself.

### Settings keys

`open_in` (`app` | `browser`), `player_terms` (the version of our documents that was accepted), `player_signed_in` (`1` after a
finished sign-in; only chooses tracking prevention, it is not proof that the session is valid) and
`player_delete` (`1` while a deletion is pending). None of them is exported.

### When it fails

| What | Result |
|---|---|
| No WebView2 runtime (`wry::webview_version()` fails) | Browser, and Settings explains it |
| The webview cannot be created or prepared | Browser, with a notification |
| `onError` from YouTube | Message in the bar, *Open in browser* as primary button |
| Error 153 | Same, with YouTube's code in the message: it is a bug of ours |
| No `ready` within 15 seconds | "The player is taking too long" in the bar. It goes away if the video starts |
| Autoplay refused | Nothing: YouTube's own play button is there |
| Google refuses the sign-in | Its message stays; *Cancel* goes back. Playing without an account still works |

## Platforms and order

1. **Windows**, the first release with the player.
2. **macOS**, only after a check on a real Mac: WebKit does full screen in its own window, so the app
   must not toggle its own, and it may keep the session out of the embed. If so, macOS ships without
   sign-in.
3. **Linux** keeps the browser. The player would force the whole app onto X11 and add about 500 MB of
   packages.

`wry` is a dependency only where the player ships, so Linux builds do not change.

## YouTube's rules this design follows

- At least 200x200, nothing drawn over the player, no ads or links blocked.
- One player. It starts only after a click and pauses when minimised.
- A link to YouTube's Terms, a privacy policy accepted before use and always reachable, and a link to
  Google's Privacy Policy. This needs a new `PRIVACY.md`.
- **Made for kids.** Section III.E.4.j of the Developer Policies: "API Clients must look up the Made For
  Kids status of each YouTube video that it embeds", and turn off tracking for those that are. The
  lookup is only offered through the Data API, and all three reviewers of this area found no exception
  for apps without a key. **The app does not do this**, by decision of the owner: it would need a key to
  play anything. Confirming that the user is an adult does not replace it. YouTube could object to an app
  distributed like this, or stop its player from working. The check was built and removed; it is one
  `videos.list` call per video if it has to come back.
- Signing in inside a webview is not forbidden by the texts reviewed, but Google says it may refuse it.

This is a reading of the rules, not legal advice.

## Documents to change

- `PRIVACY.md` and `TERMS.md`, new. They say that the app uses YouTube API Services; what it stores;
  that the player stores cookies and, after signing in, the session of the Google account, which other
  programs of the same Windows user may be able to use; that ads and third parties are contacted; and
  that WebView2 sends diagnostic data to Microsoft.
- `README.md`: "no account, no telemetry" and the list of hosts are no longer exact;
  the data folder table gains the player folder.
- `docs/spec.md`: the player leaves "Out of scope"; login, hosts and what a click does.
- `docs/architecture.md`: the player and its rules.
- `Packager.toml`: `appdata-paths` with the player folder only, never the library.

## Checks

First of all, before the rest is built: 200 openings **from a card click** during refreshes and image
loads, in a release build, without one crash. And playing signed in with tracking prevention at Basic.

Automatic, without network: choosing player or
browser, parsing page messages and dropping old ones, the navigation rules for both webviews including
lookalike hosts, the zoom for each size, the pause
that arrives before `ready`, a pending deletion, and the settings keys staying out of backups.

By hand on Windows, with a release build, the installer and the portable zip:

- Full screen with the button, F and Esc; from a maximised window; on a second monitor with other
  scaling; closing while full screen.
- Sound stops when going back, on minimise, when changing video and when quitting.
- A dialog, a sidebar menu and a notification while a video plays: each can be read and used.
- Two copies of the app: playing in one while the other deletes the data.
- Minimising while the video loads.
- Signed out, signed in, after a restart, and after deleting the data. Premium if an account has it.
- A video that refuses embedding, one with an age limit, a Short, a live stream, no connection.
- No WebView2 runtime.
- Keyboard: from the card to the player, out to the bar, and back to the card.

## Left to the builder

Names, file split, exact texts in both languages, and the exact list of sign-in hosts, which comes from
watching real sign-ins with a password, a second factor and a passkey. gpui reports visibility through
`Window::observe_window_visibility`.
