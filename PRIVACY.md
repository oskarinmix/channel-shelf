# Privacy policy

Version 1, 31 December 2026.

Channel Shelf is a desktop app. It has no server, no account of its own and no telemetry: its authors receive nothing from your computer. This page explains what the app stores, whom it contacts and what others can learn when it does.

Channel Shelf uses **YouTube API Services**. Google's own policy is at <https://policies.google.com/privacy>.

## What is stored on your computer

| What | Where on Windows |
|---|---|
| Your lists, channels, videos, favorites, tags, what you watched, and settings. Your API key, if you add one, without encryption. | `%APPDATA%\ChannelShelf\data` |
| Only if you use the player: its cookies and cache and, if you sign in, the session of your Google account. | `%LOCALAPPDATA%\ChannelShelf\data\player` |

[README.md](README.md#privacy) lists the folders for macOS and Linux. Exports and backups never include the API key or anything from the player.

The app remembers every video you watched, also those the list no longer shows, until you mark it as not watched.

Durations and view counts that come from the YouTube API are refreshed or deleted within 30 days, and so are the videos that YouTube's public feeds have not listed since, unless you marked them as watched, favorite, for later or hidden, or tagged them. Of those, the title and date stay until you remove the mark.

## Who is contacted

- **YouTube and Google**, to read channels, videos and pictures, and to check your API key and use it. They receive your IP address and what was asked for.
- **GitHub**, only when you press *Check for updates*.
- **The player**, only on Windows and only when you play a video or sign in, loads YouTube's own player. YouTube, Google and the advertisers and other companies they work with can then store and read cookies and similar data, show ads, and learn what you watch and how, as on youtube.com. Channel Shelf neither controls nor sees that.
- **Microsoft**: the player uses the WebView2 component of Windows, which can send diagnostic data to Microsoft. See <https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy>.

The player works the same for every video, including those made for kids: Channel Shelf does not check which ones are, and YouTube's tracking is not turned off for them. That is why it asks you to confirm that you are an adult before the first one.

## Signing in to YouTube

Signing in is optional. You do it on Google's own page inside the app, and your password goes to Google. Channel Shelf does not read your password, your name, your email address or your cookies. It only remembers that a sign-in finished.

The session that stays on your computer is that of your whole Google account, not only YouTube. Another program running as the same Windows user may be able to use it. While you are signed in, the player blocks fewer trackers, because YouTube could not recognize your session otherwise.

## Deleting your data

- *Settings → Player → Sign out and delete player data* deletes everything the player stored, including the session.
- You can also end the session at <https://myaccount.google.com/device-activity>.
- *Settings → Remove key* deletes the API key. You can revoke it at <https://console.cloud.google.com/apis/credentials>.
- To delete everything, close the app and delete the folders above. The Windows uninstaller also offers to delete the player's data.

## Children

Channel Shelf is not directed at children, and its player is only for people aged 18 or older.

## Changes and contact

Changes to this page are published in this repository. If they affect what you agreed to, the app asks you again when it starts or when you play a video, and does not use your API key, the player or the sign-in until you agree. For questions, open an issue at <https://github.com/oskarinmix/channel-shelf/issues>. Issues are public, so leave personal data out.
