#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod brand;
mod dialogs;
mod feed_view;
mod format;
mod i18n;
mod images;
mod motion;
mod player;
mod shell;
mod sidebar;
mod state;
mod transfer;
mod updates;
mod video_card;

use channel_shelf_core::Store;
use gpui_kit::{
    component::{ActiveTheme, StyledExt},
    *,
};
use i18n::Lang;
use std::{path::PathBuf, sync::Arc};

const DATABASE_FILE: &str = "library.sqlite3";

fn main() {
    let lang = sys_locale::get_locale()
        .map(|locale| Lang::from_code(&locale))
        .unwrap_or_default();
    gpui_kit::application()
        .with_assets(brand::Assets)
        .with_http_client(Arc::new(images::ImageClient::new()))
        .run(move |cx| {
            gpui_kit::init(cx);
            brand::init(cx).expect("the bundled font and themes are valid");
            lang.apply(cx);
            shell::bind_keys(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                let store = blocking::unblock(move || open_store(lang)).await;
                cx.update(|cx| {
                    let options = WindowOptions {
                        window_bounds: Some(WindowBounds::centered(
                            None,
                            size(px(1280.), px(820.)),
                            cx,
                        )),
                        window_min_size: Some(size(px(680.), px(500.))),
                        titlebar: Some(TitlebarOptions {
                            title: Some(lang.app_name().into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    };
                    match store {
                        Ok(store) => {
                            gpui_kit::open_window(options, cx, move |window, cx| {
                                window.set_window_title(lang.app_name());
                                let state = cx.new(|cx| state::AppState::new(store, cx));
                                cx.new(|cx| shell::Shell::new(state, window, cx))
                            })
                            .detach_and_log_err(cx);
                        }
                        Err(error) => {
                            gpui_kit::open_window(options, cx, move |window, cx| {
                                window.set_window_title(lang.app_name());
                                state::ThemeChoice::System.apply(window, cx);
                                cx.new(|_| StartupError(format!("{error:#}")))
                            })
                            .detach_and_log_err(cx);
                        }
                    }
                });
            })
            .detach();
        });
}

fn open_store(lang: Lang) -> anyhow::Result<Store> {
    let directory = if let Some(directory) = std::env::var_os("CHANNEL_SHELF_DATA") {
        PathBuf::from(directory)
    } else {
        directories::ProjectDirs::from("", "", "ChannelShelf")
            .ok_or_else(|| anyhow::anyhow!(lang.data_path_missing()))?
            .data_dir()
            .to_owned()
    };
    // Keep the path in the error so an inaccessible custom directory can be found.
    use anyhow::Context as _;
    std::fs::create_dir_all(&directory).with_context(|| directory.display().to_string())?;
    let path = directory.join(DATABASE_FILE);
    Store::open(&path).with_context(|| path.display().to_string())
}

struct StartupError(String);

impl Render for StartupError {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = Lang::get(cx);
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .v_flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .id("database-error")
                    .test_support()
                    .v_flex()
                    .max_w(px(460.))
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .font_semibold()
                            .child(lang.database_unavailable()),
                    )
                    .child(lang.database_help())
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.0.clone()),
                    ),
            )
    }
}

#[cfg(all(test, feature = "driver"))]
mod driver_fixture {
    use super::{DATABASE_FILE, PathBuf, Store};
    use channel_shelf_core::{ChannelInfo, TagTarget, VideoInfo, VideoKind, now, store::Origin};

    #[test]
    #[ignore = "writes a fresh library for manual driver checks"]
    fn seed_driver_library() {
        let directory = PathBuf::from(std::env::var_os("CHANNEL_SHELF_FIXTURE").unwrap());
        let path = directory.join(DATABASE_FILE);
        assert!(!path.exists(), "use a fresh fixture directory");
        let store = Store::open(&path).unwrap();
        store.set_setting("language", Some("en")).unwrap();
        store.set_setting("theme", Some("light")).unwrap();
        let learning = store.create_category("Learning").unwrap();
        let science = store.create_list(learning, "Science and ideas").unwrap();
        let coding = store.create_list(learning, "Programming").unwrap();
        let reading = store.create_list(learning, "Reading list").unwrap();
        let interests = store.create_category("Interests").unwrap();
        let nature = store.create_list(interests, "Wildlife").unwrap();
        let now = now();
        let samples = [
            (
                "UF8uR6Z6KLc",
                "Steve Jobs’ 2005 Stanford commencement address",
                VideoKind::Video,
            ),
            ("jNQXAC9IVRw", "Me at the zoo", VideoKind::Short),
            (
                "iCvmsMzlF7o",
                "The power of vulnerability and what it means to show up even when the outcome is uncertain",
                VideoKind::Live,
            ),
            (
                "x0300000000",
                "Watching the Perseids from a rooftop",
                VideoKind::Video,
            ),
        ];
        for (index, (list, title)) in [
            (science, "Open Lecture Notes"),
            (nature, "Field Notes"),
            (coding, "Systems Workshop"),
            (reading, "Night Sky Diary"),
        ]
        .into_iter()
        .enumerate()
        {
            let channel = ChannelInfo {
                id: format!("UC{index:022}"),
                title: title.into(),
                handle: None,
                avatar_url: (index == 0).then(|| {
                    let (video, _, _) = samples[index];
                    format!("https://i.ytimg.com/vi/{video}/mqdefault.jpg")
                }),
            };
            store.add_channel(list, &channel).unwrap();
            let videos = (0..20)
                .map(|offset| {
                    let (id, title, kind) = samples[index];
                    VideoInfo {
                        id: if offset == 0 {
                            id.into()
                        } else {
                            format!("x{index:02}{offset:08}")
                        },
                        title: if offset == 0 {
                            title.into()
                        } else {
                            format!("Notes from {title}, part {}", offset + 1)
                        },
                        published_at: now - (offset * 3 + index as i64) * 86_400,
                        kind: Some(kind),
                        views: Some(21_306 + offset as u64 * 731),
                        duration: Some(if index == 1 { 19 } else { 904 }),
                    }
                })
                .collect::<Vec<_>>();
            store
                .upsert_videos(&channel.id, &videos, Origin::Rss, now - 8 * 86_400)
                .unwrap();
        }
        store.set_watched(samples[0].0, true, now).unwrap();
        store.set_later(samples[1].0, true, now).unwrap();

        let channel = |index: usize| format!("UC{index:022}");
        for favorite in [0, 3] {
            store
                .set_favorite_channel(&channel(favorite), true, now)
                .unwrap();
        }
        // A favourite that is in no list is still followed.
        store.set_channel_lists(&channel(3), &[]).unwrap();
        for video in [samples[0].0, samples[2].0] {
            store.set_favorite_video(video, true, now).unwrap();
        }
        let tags: [(TagTarget, &[&str]); 4] = [
            (
                TagTarget::Channel(channel(0)),
                &["lectures", "Ciencia ficción"],
            ),
            (TagTarget::Channel(channel(3)), &["astronomy"]),
            (TagTarget::Video(samples[1].0.into()), &["classics"]),
            (TagTarget::Video(samples[2].0.into()), &["Ciencia ficción"]),
        ];
        for (target, names) in tags {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            store.set_tags(&target, &names).unwrap();
        }
    }
}
