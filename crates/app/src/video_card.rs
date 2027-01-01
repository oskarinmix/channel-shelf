use crate::{
    brand, dialogs, format, i18n::Lang, images::LruImageCache, motion, shell::Shell,
    state::AppState,
};
use channel_shelf_core::{Scope, TagTarget, Video, VideoKind, is_video_id};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Icon, Sizable, StyledExt, WindowExt,
        button::{Button, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
        notification::Notification,
        tooltip::Tooltip,
    },
    prelude::FluentBuilder,
    *,
};

const TITLE_LINE_HEIGHT: f32 = 20.;
const DETAILS_HEIGHT: f32 = 34.;
const RADIUS: Pixels = px(10.);

pub fn height(width: f32) -> f32 {
    thumbnail_height(width) + 8. + 2. * TITLE_LINE_HEIGHT + 2. + DETAILS_HEIGHT
}

fn thumbnail_height(width: f32) -> f32 {
    (width * 9. / 16.).round()
}

/// What every card in the grid shares.
pub struct Grid {
    pub width: f32,
    pub now: i64,
    pub lang: Lang,
    pub state: Entity<AppState>,
    pub shell: WeakEntity<Shell>,
    pub images: Entity<LruImageCache>,
    /// The video last seen in the player, whose card gets the focus back.
    pub played: Option<(String, FocusHandle)>,
}

pub fn card(video: &Video, grid: &Grid, window: &mut Window, cx: &mut App) -> AnyElement {
    let Grid {
        width, now, lang, ..
    } = *grid;
    let (hover, on_hover) = motion::hover(
        SharedString::from(format!("hover-{}", video.id)),
        window,
        cx,
    );
    let watched = motion::toggle(
        SharedString::from(format!("watched-{}", video.id)),
        video.watched_at.is_some(),
        motion::NORMAL,
        window,
        cx,
    );
    let theme = cx.theme();
    let ring = theme.ring;
    let id = SharedString::from(format!("video-{}", video.id));
    let actions = VideoActions {
        video: video.clone(),
        state: grid.state.clone(),
        shell: grid.shell.clone(),
        lang,
    };
    let open = actions.clone();
    let menu_actions = actions.clone();
    let more_actions = actions.clone();
    let relative_date = format::relative_date(video.published_at, now, lang);
    let views = video.views.map(|count| format::views(count, lang));
    let stale_views = views
        .as_ref()
        .filter(|_| now.saturating_sub(video.views_at) > 7 * 86_400)
        .map(|views| lang.views_as_of(views, &format::date(video.views_at, lang)));
    let metadata = views.map_or(relative_date.clone(), |views| {
        format!("{views} · {relative_date}")
    });
    let title = video.title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title_tooltip = title.clone();
    let favorite = video.favorite_at.is_some();
    let thumbnail = div()
        .relative()
        .w_full()
        .h(px(thumbnail_height(width)))
        .rounded(RADIUS)
        .overflow_hidden()
        .bg(theme.muted)
        .text_color(theme.muted_foreground)
        .child(
            div()
                .absolute()
                .inset_0()
                .h_flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Image).size(px(26.))),
        )
        .when(is_video_id(&video.id), |thumbnail| {
            thumbnail.child(
                motion::Thumbnail::new(
                    grid.images.clone(),
                    Resource::Uri(video.thumbnail_url().into()),
                )
                .radius(RADIUS)
                .zoom(hover),
            )
        })
        .child(
            div()
                .absolute()
                .bottom_2()
                .left_2()
                .h_flex()
                .gap_1()
                .children(match video.kind {
                    VideoKind::Video => None,
                    VideoKind::Short => Some(badge(lang.short_label().into(), cx)),
                    VideoKind::Live => Some(
                        badge(lang.live_label().into(), cx)
                            .bg(theme.primary)
                            .text_color(theme.primary_foreground),
                    ),
                })
                .when(watched > 0.0, |badges| {
                    badges.child(
                        div()
                            .opacity(watched)
                            .child(badge(lang.watched_label().into(), cx)),
                    )
                }),
        )
        .children(video.duration.map(|seconds| {
            div()
                .absolute()
                .bottom_2()
                .right_2()
                .child(badge(format::duration(seconds).into(), cx))
        }));

    div()
        .id(id)
        .test_support()
        .group("video-card")
        .relative()
        .w(px(width))
        .h(px(height(width)))
        .flex_shrink_0()
        .on_hover(on_hover)
        .child(
            div()
                .id("open-video")
                .test_support()
                .role(Role::Button)
                .aria_label(video.title.clone())
                .map(|card| match &grid.played {
                    Some((id, focus)) if *id == video.id => card.track_focus(focus),
                    _ => card.focusable().tab_stop(true),
                })
                .v_flex()
                .size_full()
                .rounded(RADIUS)
                .cursor_pointer()
                .focus_visible(move |style| style.border_1().border_color(ring))
                .on_click(move |_, _, cx| open.open_video(cx))
                .child(thumbnail)
                .child(
                    div()
                        .id("video-title")
                        .test_support()
                        .mt(px(8.))
                        .h(px(TITLE_LINE_HEIGHT * 2.))
                        .flex_shrink_0()
                        .font_semibold()
                        .text_size(px(15.))
                        .line_height(px(TITLE_LINE_HEIGHT))
                        .line_clamp(2)
                        .text_ellipsis()
                        .tooltip(move |window, cx| {
                            Tooltip::new(title_tooltip.clone())
                                .max_w(px(420.))
                                .build(window, cx)
                        })
                        .child(title),
                )
                .child(
                    div()
                        .v_flex()
                        .mt(px(2.))
                        .h(px(DETAILS_HEIGHT))
                        .flex_shrink_0()
                        .text_color(theme.muted_foreground)
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .child(channel_line(&actions, cx))
                        .child(
                            div()
                                .id("video-metadata")
                                .test_support()
                                .truncate()
                                .when_some(stale_views, |stats, tooltip| {
                                    stats.tooltip(move |window, cx| {
                                        Tooltip::new(tooltip.clone()).build(window, cx)
                                    })
                                })
                                .child(metadata),
                        ),
                ),
        )
        .child(
            div()
                .absolute()
                .top_2()
                .right_2()
                .h_flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .invisible()
                        .group_hover("video-card", |style| style.visible())
                        .opacity(hover)
                        .child(actions.quick_button("toggle-watched", VideoAction::Watched, cx))
                        .child(actions.quick_button("toggle-later", VideoAction::Later, cx))
                        .child(actions.quick_button("toggle-hidden", VideoAction::Hidden, cx)),
                )
                // Outside that group so that a favourite keeps its star
                // without hover. Last, so that it leaves no gap before the menu.
                .child(
                    actions
                        .quick_button("toggle-favorite", VideoAction::Favorite, cx)
                        .when(!favorite, |star| {
                            star.invisible()
                                .group_hover("video-card", |style| style.visible())
                                .opacity(hover)
                        }),
                )
                .child(on_picture(
                    Button::new("video-actions")
                        .small()
                        .custom(brand::sidebar_button(cx))
                        .icon(IconName::Ellipsis)
                        .accessibility_label(lang.video_actions())
                        .tooltip(lang.video_actions())
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                            more_actions.menu(menu, cx)
                        }),
                    cx,
                )),
        )
        .context_menu(move |menu, _, cx| menu_actions.menu(menu, cx))
        .occlude(true)
        .into_any_element()
}

/// The channel name, which leads to its videos, and the video's tags, on the one
/// line the card's fixed height has for them.
fn channel_line(actions: &VideoActions, cx: &App) -> Div {
    let video = &actions.video;
    let theme = cx.theme();
    let (tag_color, hover_color) = (theme.link, theme.foreground);
    let scope = &actions.state.read(cx).query.scope;
    let here = matches!(scope, Scope::Channel(id) if *id == video.channel_id);
    let open = actions.clone();
    let tooltip = actions.lang.open_channel_feed();
    // Not a Tab stop: the card's menu has the same for the keyboard.
    let name = div()
        .id("video-channel")
        .test_support()
        .min_w_0()
        .truncate()
        .when(!here, |name| {
            name.role(Role::Link)
                .aria_label(video.channel_title.clone())
                .hover(move |style| style.text_color(hover_color).underline())
                .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                .on_click(move |_, window, cx| {
                    // The rest of the card opens the video.
                    cx.stop_propagation();
                    open.run(VideoAction::OpenChannel, window, cx);
                })
        })
        .child(video.channel_title.clone());
    let line = div().h_flex().gap(px(6.)).child(name);
    if video.tags.is_empty() {
        return line;
    }
    let names: Vec<String> = video.tags.iter().map(|tag| format!("#{tag}")).collect();
    let all = SharedString::from(names.join("\n"));
    line.child(
        div()
            .id("video-tags")
            .test_support()
            // Capped so long tags cannot squeeze out the channel name.
            .flex_shrink_0()
            .max_w(relative(0.45))
            .truncate()
            .text_color(tag_color)
            .tooltip(move |window, cx| Tooltip::new(all.clone()).max_w(px(420.)).build(window, cx))
            .child(names.join(" ")),
    )
}

/// Dark in both themes: it sits on a picture.
fn badge(text: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .bg(theme.sidebar.opacity(0.9))
        .text_color(theme.sidebar_foreground)
        .px(px(6.))
        .py(px(2.))
        .rounded(px(6.))
        .text_size(px(11.))
        .line_height(px(14.))
        .font_bold()
        .child(text)
}

/// A solid backing, so a button reads on any thumbnail.
fn on_picture(button: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex_shrink_0()
        .rounded(theme.radius)
        .bg(theme.sidebar)
        .child(button)
}

#[derive(Clone)]
struct VideoActions {
    video: Video,
    state: Entity<AppState>,
    shell: WeakEntity<Shell>,
    lang: Lang,
}

#[derive(Clone, Copy)]
enum VideoAction {
    Favorite,
    Watched,
    Later,
    Hidden,
    OpenInBrowser,
    CopyLink,
    OpenChannel,
}

impl VideoActions {
    fn open_video(&self, cx: &mut App) {
        if is_video_id(&self.video.id) {
            self.state
                .update(cx, |state, cx| state.open_video(&self.video, cx));
        }
    }

    fn menu(&self, menu: PopupMenu, cx: &App) -> PopupMenu {
        menu.item(self.item(VideoAction::Favorite))
            .item(self.item(VideoAction::Watched))
            .item(self.item(VideoAction::Later))
            .item(self.item(VideoAction::Hidden))
            .separator()
            .item(self.edit_tags_item())
            .item(self.favorite_channel_item(cx))
            .separator()
            .item(self.item(VideoAction::OpenInBrowser))
            .item(self.item(VideoAction::CopyLink))
            .item(self.item(VideoAction::OpenChannel))
    }

    fn presentation(&self, action: VideoAction) -> (&'static str, IconName) {
        let lang = self.lang;
        match action {
            VideoAction::Favorite if self.video.favorite_at.is_some() => {
                (lang.remove_favorite_video(), IconName::StarFill)
            }
            VideoAction::Favorite => (lang.add_favorite_video(), IconName::Star),
            VideoAction::Watched if self.video.watched_at.is_some() => {
                (lang.mark_unwatched(), IconName::Clock)
            }
            VideoAction::Watched => (lang.mark_watched(), IconName::CircleCheck),
            VideoAction::Later if self.video.later_at.is_some() => {
                (lang.remove_from_later(), IconName::BookmarkMinus)
            }
            VideoAction::Later => (lang.save_for_later(), IconName::BookmarkPlus),
            VideoAction::Hidden if self.video.hidden_at.is_some() => {
                (lang.unhide_video(), IconName::Eye)
            }
            VideoAction::Hidden => (lang.hide_video(), IconName::EyeOff),
            VideoAction::OpenInBrowser => (lang.open_in_browser(), IconName::ExternalLink),
            VideoAction::CopyLink => (lang.copy_video_link(), IconName::Link),
            VideoAction::OpenChannel => (lang.open_channel_feed(), IconName::ListVideo),
        }
    }

    fn item(&self, action: VideoAction) -> PopupMenuItem {
        let (label, icon) = self.presentation(action);
        let actions = self.clone();
        PopupMenuItem::new(label)
            .icon(icon)
            .on_click(move |_, window, cx| actions.run(action, window, cx))
    }

    fn edit_tags_item(&self) -> PopupMenuItem {
        let video = self.video.clone();
        let state = self.state.clone();
        PopupMenuItem::new(self.lang.edit_tags())
            .icon(IconName::Tag)
            .on_click(move |_, window, cx| {
                dialogs::edit_tags(
                    &state,
                    TagTarget::Video(video.id.clone()),
                    &video.title,
                    &video.tags,
                    window,
                    cx,
                )
            })
    }

    /// Built when the menu opens, so it reads the favourites as they are then.
    fn favorite_channel_item(&self, cx: &App) -> PopupMenuItem {
        let id = self.video.channel_id.clone();
        let favorite = self
            .state
            .read(cx)
            .favorites
            .iter()
            .any(|channel| channel.id == id);
        let (label, icon) = if favorite {
            (self.lang.remove_favorite_channel(), IconName::StarOff)
        } else {
            (self.lang.add_favorite_channel(), IconName::Star)
        };
        let state = self.state.clone();
        PopupMenuItem::new(label)
            .icon(icon)
            .on_click(move |_, _, cx| {
                state.update(cx, |state, cx| {
                    state.set_favorite_channel(id.clone(), !favorite, cx)
                });
            })
    }

    fn quick_button(&self, id: &'static str, action: VideoAction, cx: &App) -> Div {
        let (label, icon) = self.presentation(action);
        let mut icon = Icon::new(icon);
        if matches!(action, VideoAction::Favorite) && self.video.favorite_at.is_some() {
            icon = icon.text_color(cx.theme().sidebar_primary);
        }
        let actions = self.clone();
        let button = Button::new(id)
            .small()
            .custom(brand::sidebar_button(cx))
            .icon(icon)
            .tab_stop(false)
            .accessibility_label(label)
            .tooltip(label)
            .on_click(move |_, window, cx| actions.run(action, window, cx));
        on_picture(button, cx)
    }

    fn run(&self, action: VideoAction, window: &mut Window, cx: &mut App) {
        match action {
            VideoAction::OpenInBrowser => {
                if is_video_id(&self.video.id) {
                    self.state
                        .update(cx, |state, cx| state.open_in_browser(&self.video, cx));
                }
            }
            VideoAction::CopyLink => {
                if is_video_id(&self.video.id) {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.video.url()));
                    window.push_notification(Notification::info(self.lang.video_link_copied()), cx);
                }
            }
            VideoAction::OpenChannel => {
                let (id, title) = (&self.video.channel_id, &self.video.channel_title);
                self.shell
                    .update(cx, |shell, cx| {
                        shell.open_channel(id.clone(), title.clone(), window, cx)
                    })
                    .ok();
            }
            action => {
                let video = self.video.clone();
                self.state.update(cx, |state, cx| {
                    state.change(
                        move |store| {
                            let now = channel_shelf_core::now();
                            match action {
                                VideoAction::Favorite => store.set_favorite_video(
                                    &video.id,
                                    video.favorite_at.is_none(),
                                    now,
                                ),
                                VideoAction::Watched => {
                                    store.set_watched(&video.id, video.watched_at.is_none(), now)
                                }
                                VideoAction::Later => {
                                    store.set_later(&video.id, video.later_at.is_none(), now)
                                }
                                VideoAction::Hidden => {
                                    store.set_hidden(&video.id, video.hidden_at.is_none(), now)
                                }
                                _ => unreachable!(),
                            }
                        },
                        cx,
                    )
                });
            }
        }
    }
}
