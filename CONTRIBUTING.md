# Contributing

Bug reports, translations and pull requests are welcome. For a large change, open an issue first so we can agree on the approach.

## Layout

- `crates/core`: storage, YouTube sources, feed logic, import and export. It has no UI code.
- `crates/app`: the desktop app, built with [GPUI](https://gpui.rs) and [GPUI Kit](https://gpui-kit.com).

[docs/architecture.md](docs/architecture.md) explains how they fit together and the rules the code follows. [docs/spec.md](docs/spec.md) describes what version 1 should do.

## Before you open a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Tests never use the network. To try the real YouTube sources by hand:

```sh
cargo run -p channel-shelf-core --example live_check -- @letsgetrusty
```

To use a separate data folder while developing, set `CHANNEL_SHELF_DATA` to its path. The player then keeps its own data in `player` inside it.

## Translations

Strings are in `crates/app/src/i18n/`, with English and Spanish side by side. Each one needs both languages or the app does not compile. To add a language, add a variant to `Lang` and a column to the `strings!` macro.

## Releases

1. Set the new version in `Cargo.toml` and `Packager.toml`.
2. Push a tag such as `v0.2.0`.
3. The Release workflow builds every package and creates a draft release. Check it, then publish it.
