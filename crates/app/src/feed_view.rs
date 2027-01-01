use crate::{
    brand, dialogs,
    i18n::Lang,
    motion,
    shell::Shell,
    sidebar::{self, edit_channel_tags, favorite_label},
    video_card,
};
use channel_shelf_core::{FeedQuery, Scope, Sort, Tab, now};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon, Sizable, StyledExt,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::Input,
        menu::{DropdownMenu, PopupMenuItem},
        progress::Progress,
        scroll::Scrollbar,
        spinner::Spinner,
        tab::TabBar,
    },
    prelude::FluentBuilder,
    *,
};

const MIN_CARD_WIDTH: f32 = 222.;
const COLUMN_GAP: f32 = 18.;
const GRID_GUTTER: f32 = 24.;
const TABS: [Tab; 4] = [Tab::All, Tab::Videos, Tab::Shorts, Tab::Live];
const SORTS: [Sort; 4] = [Sort::Newest, Sort::Oldest, Sort::MostViewed, Sort::Trending];

impl Shell {
    pub(crate) fn feed_view(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lang = Lang::get(cx);
        let state = self.state.read(cx);
        let query = state.query.clone();
        let refreshing = state.refreshing;
        let compact_sidebar = state.compact_sidebar;
        let feed_width = feed_width(window, compact_sidebar);
        // With a compact sidebar the logo takes some of the header's only line.
        let logo = if compact_sidebar { 180. } else { 0. };
        let narrow = is_narrow(feed_width - logo);
        let ready = state.loaded && self.previous_scope_feed.is_none();
        let title = self.scope_title(&query.scope, lang, cx);
        let count = state.videos.len();
        let count_label = if ready {
            lang.video_count(count)
        } else {
            lang.loading_feed().to_owned()
        };
        let theme = cx.theme().clone();
        let sort = (query.scope != Scope::Watched).then(|| self.sort_control(query.sort, lang));
        let saved = shows_marked(&query.scope);
        let mut search = Some(self.search_control(lang, cx));
        let filters = div()
            .h_flex()
            .items_center()
            .gap_3()
            .flex_shrink_0()
            .children(sort)
            .when(!saved, |row| {
                row.child(
                    Checkbox::new("hide-watched")
                        .small()
                        .label(lang.shell_hide_watched())
                        .checked(query.hide_watched)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            this.scroll_to_top();
                            this.state.update(cx, |state, cx| {
                                state.update_query(|query| query.hide_watched = *checked, cx)
                            });
                        })),
                )
            });
        let tabs = TabBar::new("video-tabs")
            .pill()
            .small()
            .selected_index(
                TABS.iter()
                    .position(|tab| *tab == query.tab)
                    .unwrap_or_default(),
            )
            .children([
                lang.tab_all(),
                lang.tab_videos(),
                lang.tab_shorts(),
                lang.tab_live(),
            ])
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(&tab) = TABS.get(*index) {
                    this.scroll_to_top();
                    this.state.update(cx, |state, cx| {
                        state.update_query(|query| query.tab = tab, cx)
                    });
                }
            }));
        let refresh = Button::new("refresh-videos")
            .outline()
            .flex_shrink_0()
            .icon(IconName::RefreshCw)
            .label(match refreshing {
                Some((done, total)) => lang.refresh_progress(done, total),
                None => lang.refresh_videos().to_owned(),
            })
            .loading(refreshing.is_some())
            .disabled(refreshing.is_some())
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)));
        let clear_history = (query.scope == Scope::Watched).then(|| {
            Button::new("clear-history")
                .small()
                .ghost()
                .flex_shrink_0()
                .label(lang.shell_clear_history())
                .on_click(cx.listener(|this, _, window, cx| {
                    dialogs::clear_history(&this.state, window, cx)
                }))
        });

        // Only while a refresh runs; endless until the channels are counted.
        let progress = refreshing.map(|(done, total)| {
            Progress::new("refresh-progress")
                .with_size(px(2.))
                .value(done as f32 * 100. / total.max(1) as f32)
                .loading(total == 0)
                .accessibility_label(lang.refresh_progress(done, total))
                .absolute()
                .left_0()
                .bottom_0()
        });
        let mut header = div()
            .relative()
            .v_flex()
            .flex_shrink_0()
            .px(px(gutter(feed_width)))
            .pt_5()
            .pb_3()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .h_flex()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .v_flex()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("scope-title")
                                            .test_support()
                                            .role(Role::Heading)
                                            .aria_label(title.clone())
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(28.))
                                            .line_height(px(40.))
                                            .font_bold()
                                            .child(title),
                                    )
                                    .children(self.channel_actions(&query.scope, narrow, lang, cx)),
                            )
                            .children(self.channel_tags(&query.scope, cx))
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_4()
                                    .child(
                                        div()
                                            .id("video-count")
                                            .test_support()
                                            .aria_label(count_label.clone())
                                            .text_sm()
                                            .text_color(theme.muted_foreground)
                                            .child(count_label),
                                    )
                                    // A compact sidebar has no room for it.
                                    .when(compact_sidebar, |row| {
                                        row.child(brand::youtube(theme.is_dark(), cx))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .flex_shrink_0()
                            .when(!narrow, |row| {
                                row.child(div().w(px(260.)).children(search.take()))
                            })
                            .children(clear_history)
                            .child(refresh),
                    ),
            );
        if narrow {
            header = header
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .flex_wrap()
                        .child(div().flex_1().min_w(px(156.)).children(search))
                        .child(filters),
                )
                .child(tabs);
        } else {
            header = header.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(tabs)
                    .child(filters),
            );
        }

        header = header.children(progress);

        // Searching and hiding watched videos are left out: they change as the
        // user types or ticks, where a fade would only get in the way.
        let content = (
            query.scope.clone(),
            std::mem::discriminant(&query.tab),
            std::mem::discriminant(&query.sort),
            ready,
        );
        let body = if !ready || count == 0 {
            self.empty_feed(ready, &query, lang, cx)
        } else {
            self.video_grid(feed_width, lang, cx)
        };
        div()
            .id("feed-view")
            .test_support()
            .v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(header)
            .child(motion::fade_in(
                content,
                0.35,
                div().flex().flex_col().flex_1().min_h_0().child(body),
            ))
    }

    /// Keeps the same videos on screen when the sidebar changes its width, and with
    /// it the number of columns.
    pub(crate) fn keep_feed_place(&self, compact: bool, window: &Window) {
        let handle = self.grid_scroll.0.borrow().base_handle.clone();
        let size = |compact| GridSize::new(feed_width(window, compact));
        let offset = -f32::from(handle.offset().y);
        let (offset, top) = size(!compact).same_place(&size(compact), offset, self.grid_top.get());
        self.grid_top.set(top);
        handle.set_offset(point(px(0.), px(-offset)));
    }

    fn search_control(&self, lang: Lang, cx: &mut Context<Self>) -> AnyElement {
        let color = cx.theme().muted_foreground;
        let clear = (!self.search.read(cx).value().is_empty()).then(|| {
            Button::new("clear-search")
                .xsmall()
                .ghost()
                .icon(IconName::X)
                .accessibility_label(lang.clear_search())
                .tooltip(lang.clear_search())
                .on_click(cx.listener(|this, _, window, cx| this.clear_search(window, cx)))
        });
        let mut input = Input::new(&self.search)
            .id("video-search")
            .aria_label(lang.search_videos())
            .prefix(Icon::new(IconName::Search).size(px(15.)).text_color(color));
        if let Some(clear) = clear {
            input = input.suffix(clear);
        }
        input.into_any_element()
    }

    fn sort_control(&self, selected: Sort, lang: Lang) -> AnyElement {
        let state = self.state.clone();
        let scroll = self.grid_scroll.clone();
        Button::new("sort-videos")
            .small()
            .ghost()
            .label(sort_label(selected, lang))
            .icon(IconName::ChevronsUpDown)
            .accessibility_label(lang.sort_videos())
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                SORTS.into_iter().fold(menu, |menu, sort| {
                    let state = state.clone();
                    let scroll = scroll.clone();
                    menu.item(
                        PopupMenuItem::new(sort_label(sort, lang))
                            .checked(selected == sort)
                            .on_click(move |_, _, cx| {
                                scroll
                                    .0
                                    .borrow()
                                    .base_handle
                                    .set_offset(point(px(0.), px(0.)));
                                state.update(cx, |state, cx| {
                                    state.update_query(|query| query.sort = sort, cx)
                                });
                            }),
                    )
                })
            })
            .into_any_element()
    }

    fn scope_title(&self, scope: &Scope, lang: Lang, cx: &App) -> String {
        let state = self.state.read(cx);
        match scope {
            Scope::All => lang.all_videos().into(),
            Scope::WatchLater => lang.watch_later().into(),
            Scope::Watched => lang.watched().into(),
            Scope::Hidden => lang.hidden().into(),
            Scope::FavoriteChannels => lang.favorite_channels().into(),
            Scope::FavoriteVideos => lang.favorite_videos().into(),
            Scope::Tag(id) => state
                .tags
                .iter()
                .find(|tag| tag.id == *id)
                .map(|tag| format!("#{}", tag.name))
                .unwrap_or_default(),
            Scope::Category(id) => state
                .library
                .iter()
                .find(|category| category.id == *id)
                .map(|category| category.name.clone())
                .unwrap_or_default(),
            Scope::List(id) => state
                .library
                .iter()
                .flat_map(|category| &category.lists)
                .find(|list| list.id == *id)
                .map(|list| list.name.clone())
                .unwrap_or_default(),
            Scope::Channel(id) => state
                .channel(id)
                .map(|channel| channel.title.clone())
                .or_else(|| self.channel_title.clone())
                .unwrap_or_else(|| lang.channel_label().into()),
        }
    }

    /// The star and tag buttons of a channel's feed.
    fn channel_actions(
        &self,
        scope: &Scope,
        narrow: bool,
        lang: Lang,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Scope::Channel(id) = scope else {
            return None;
        };
        let state = self.state.read(cx);
        let on = state.favorites.iter().any(|channel| channel.id == *id);
        // Without the channel its tags are unknown, and saving would erase them.
        let channel = state.channel(id).cloned();
        let label = favorite_label(on, lang);
        let star = if on {
            // The accent itself is too pale on the light theme's background.
            Icon::new(IconName::StarFill).text_color(cx.theme().link)
        } else {
            Icon::new(IconName::Star)
        };
        let id = id.clone();
        let favorite = Button::new("favorite-channel")
            .small()
            .ghost()
            .icon(star)
            .accessibility_label(label)
            .tooltip(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                let id = id.clone();
                this.state
                    .update(cx, |state, cx| state.set_favorite_channel(id, !on, cx));
            }));
        let tags = channel.map(|channel| {
            Button::new("edit-channel-tags")
                .small()
                .ghost()
                .icon(IconName::Tag)
                .map(|button| {
                    // The words would leave no room for the channel's name.
                    if narrow {
                        button
                            .accessibility_label(lang.edit_tags())
                            .tooltip(lang.edit_tags())
                    } else {
                        button.label(lang.edit_tags())
                    }
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    edit_channel_tags(&this.state, &channel, window, cx)
                }))
        });
        Some(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .child(favorite)
                .children(tags)
                .into_any_element(),
        )
    }

    /// A channel's tags, each leading to the tag's feed.
    fn channel_tags(&self, scope: &Scope, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Scope::Channel(id) = scope else {
            return None;
        };
        let state = self.state.read(cx);
        let channel = state.channel(id)?;
        let tags: Vec<_> = channel
            .tags
            .iter()
            .filter_map(|name| state.tags.iter().find(|tag| tag.name == *name))
            .map(|tag| (tag.id, format!("#{}", tag.name)))
            .collect();
        if tags.is_empty() {
            return None;
        }
        let chips = tags.into_iter().map(|(id, name)| {
            Button::new(SharedString::from(format!("channel-tag-{id}")))
                .xsmall()
                .outline()
                .label(name)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_scope(Scope::Tag(id), None, window, cx)
                }))
        });
        Some(
            div()
                .h_flex()
                .flex_wrap()
                .gap_1()
                .children(chips)
                .into_any_element(),
        )
    }

    fn video_grid(&self, feed_width: f32, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let gutter = gutter(feed_width);
        let GridSize {
            columns,
            card_width,
            row_height,
        } = GridSize::new(feed_width);
        let videos = self.state.read(cx).videos.clone();
        let grid = video_card::Grid {
            width: card_width,
            now: now(),
            lang,
            state: self.state.clone(),
            shell: cx.weak_entity(),
            images: self.images.clone(),
            played: self.played.clone(),
        };
        let scroll = self.grid_scroll.clone();
        let last_focus = self.grid_focus.clone();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                uniform_list(
                    "video-grid",
                    videos.len().div_ceil(columns),
                    move |rows, window, cx| {
                        rows.map(|row| {
                            let focus = window
                                .use_keyed_state(("row-focus", row), cx, |_, cx| cx.focus_handle())
                                .read(cx)
                                .clone();
                            if focus.contains_focused(window, cx) {
                                let focused = window.focused(cx).map(|focus| focus.downgrade());
                                if last_focus.replace(focused.clone()) != focused
                                    && window.last_input_was_keyboard()
                                {
                                    let scroll = scroll.clone();
                                    window.defer(cx, move |window, _| {
                                        reveal_row(&scroll, row, px(row_height));
                                        window.refresh();
                                    });
                                }
                            }
                            let start = row * columns;
                            let end = (start + columns).min(videos.len());
                            div()
                                .track_focus(&focus)
                                .h_flex()
                                .items_start()
                                .px(px(gutter))
                                .pt_4()
                                .h(px(row_height))
                                .gap(px(COLUMN_GAP))
                                .children(
                                    videos[start..end]
                                        .iter()
                                        .map(|video| video_card::card(video, &grid, window, cx)),
                                )
                        })
                        .collect::<Vec<_>>()
                    },
                )
                .track_scroll(&self.grid_scroll)
                .size_full(),
            )
            .child(Scrollbar::vertical(&self.grid_scroll))
            .into_any_element()
    }

    fn empty_feed(
        &self,
        ready: bool,
        query: &FeedQuery,
        lang: Lang,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let state = self.state.read(cx);
        let library = &state.library;
        let mut buttons = Vec::new();
        let (icon, title, detail) = if !ready {
            (Some(IconName::RefreshCw), lang.loading_feed(), None)
        } else if query.scope == Scope::All
            && library.iter().all(|category| category.lists.is_empty())
            && state.favorites.is_empty()
        {
            buttons.push(
                Button::new("empty-new-list")
                    .primary()
                    .label(lang.shell_new_list())
                    .on_click(cx.listener(|this, _, window, cx| this.new_list(window, cx))),
            );
            buttons.push(
                Button::new("empty-import")
                    .outline()
                    .label(lang.shell_import())
                    .on_click(
                        cx.listener(|this, _, window, cx| dialogs::import(&this.state, window, cx)),
                    ),
            );
            (None, lang.no_lists(), Some(lang.no_lists_help()))
        } else if matches!(query.scope, Scope::List(id) if library.iter().flat_map(|category| &category.lists).any(|list| list.id == id && list.channels.is_empty()))
        {
            buttons.push(
                Button::new("empty-add-channels")
                    .primary()
                    .label(lang.shell_add_channels())
                    .on_click(cx.listener(|this, _, window, cx| this.add_channels(window, cx))),
            );
            (
                Some(IconName::ListVideo),
                lang.no_channels(),
                Some(lang.no_channels_help()),
            )
        } else if query.scope == Scope::FavoriteChannels && state.favorites.is_empty() {
            (
                Some(IconName::Star),
                lang.no_favorite_channels(),
                Some(lang.no_favorite_channels_help()),
            )
        } else if !query.search.is_empty()
            || query.tab != Tab::All
            || (query.scope != Scope::Watched && query.sort == Sort::Trending)
            || (query.hide_watched && !shows_marked(&query.scope))
        {
            (
                Some(IconName::Search),
                lang.no_matches(),
                Some(lang.no_matches_help()),
            )
        } else {
            match query.scope {
                Scope::FavoriteVideos => (
                    Some(IconName::SquareStar),
                    lang.no_favorite_videos(),
                    Some(lang.no_favorite_videos_help()),
                ),
                Scope::WatchLater => (
                    Some(IconName::Bookmark),
                    lang.no_later(),
                    Some(lang.no_later_help()),
                ),
                Scope::Watched => (
                    Some(IconName::Clock),
                    lang.no_watched(),
                    Some(lang.no_watched_help()),
                ),
                Scope::Hidden => (
                    Some(IconName::EyeOff),
                    lang.no_hidden(),
                    Some(lang.no_hidden_help()),
                ),
                _ if self.state.read(cx).refreshing.is_some() => {
                    (Some(IconName::RefreshCw), lang.loading_feed(), None)
                }
                _ => (
                    Some(IconName::Inbox),
                    lang.no_videos(),
                    Some(lang.no_videos_help()),
                ),
            }
        };
        let mark = match icon {
            None => brand::symbol(px(84.), theme.foreground)
                .mb_3()
                .into_any_element(),
            Some(icon) => div()
                .h_flex()
                .items_center()
                .justify_center()
                .size(px(56.))
                .rounded(theme.radius_lg)
                .mb_3()
                .map(|tile| {
                    if detail.is_none() {
                        tile.child(Spinner::new().color(theme.muted_foreground))
                    } else {
                        tile.bg(theme.primary)
                            .text_color(theme.primary_foreground)
                            .child(Icon::new(icon).size(px(26.)))
                    }
                })
                .into_any_element(),
        };
        div()
            .id("empty-feed")
            .test_support()
            .aria_label(title)
            .v_flex()
            .items_center()
            .justify_center()
            .flex_1()
            .p_6()
            .child(motion::fade_in(
                title,
                0.0,
                div()
                    .v_flex()
                    .items_center()
                    .max_w(px(420.))
                    .gap_2()
                    .text_center()
                    .child(mark)
                    .child(div().text_xl().font_bold().child(title))
                    .children(detail.map(|detail| {
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(detail)
                    }))
                    .when(!buttons.is_empty(), |empty| {
                        empty.child(
                            div()
                                .h_flex()
                                .justify_center()
                                .gap_2()
                                .mt_3()
                                .children(buttons),
                        )
                    }),
            ))
            .into_any_element()
    }
}

/// The feeds of marked videos, where hiding watched ones does not apply.
fn shows_marked(scope: &Scope) -> bool {
    matches!(
        scope,
        Scope::FavoriteVideos | Scope::WatchLater | Scope::Watched | Scope::Hidden
    )
}

/// Shows the whole row and an edge of its neighbours. Only visible rows exist, so
/// without that edge Tab would leave the grid at the last one.
fn reveal_row(scroll: &UniformListScrollHandle, row: usize, height: Pixels) {
    let handle = scroll.0.borrow().base_handle.clone();
    let view = handle.bounds().size.height;
    let offset = revealed_offset(-handle.offset().y, row, height, view);
    let offset = offset.clamp(px(0.), handle.max_offset().y.max(px(0.)));
    handle.set_offset(point(px(0.), -offset));
}

fn feed_width(window: &Window, compact_sidebar: bool) -> f32 {
    f32::from(window.viewport_size().width) - sidebar::width(compact_sidebar)
}

fn is_narrow(feed_width: f32) -> bool {
    feed_width < 670.
}

fn gutter(feed_width: f32) -> f32 {
    if is_narrow(feed_width) {
        18.
    } else {
        GRID_GUTTER
    }
}

struct GridSize {
    columns: usize,
    card_width: f32,
    row_height: f32,
}

impl GridSize {
    fn new(feed_width: f32) -> Self {
        let available = (feed_width - gutter(feed_width) * 2.).max(1.);
        let columns = (((available + COLUMN_GAP) / (MIN_CARD_WIDTH + COLUMN_GAP)) as usize).max(1);
        let card_width = ((available - COLUMN_GAP * (columns - 1) as f32) / columns as f32).floor();
        Self {
            columns,
            card_width,
            row_height: video_card::height(card_width) + 20.,
        }
    }

    /// The offset in `other` that keeps the top row of `offset`, and the video it
    /// goes by: `top` if that row has it, so that going back and forth does not
    /// drift, or else the first one.
    fn same_place(&self, other: &Self, offset: f32, top: usize) -> (f32, usize) {
        // A hair more, so that rounding cannot fall into the row before.
        let rows = offset.max(0.) / self.row_height + 0.001;
        let row = rows as usize;
        let video = if top / self.columns == row {
            top
        } else {
            row * self.columns
        };
        let rows = (video / other.columns) as f32 + rows.fract() - 0.001;
        (rows * other.row_height, video)
    }
}

fn revealed_offset(offset: Pixels, row: usize, height: Pixels, view: Pixels) -> Pixels {
    let edge = ((view - height) / 2.).clamp(px(0.), px(40.));
    let top = height * row as f32 - edge;
    let bottom = height * (row + 1) as f32 + edge - view;
    if bottom > top {
        return top;
    }
    offset.clamp(bottom, top)
}

fn sort_label(sort: Sort, lang: Lang) -> &'static str {
    match sort {
        Sort::Newest => lang.sort_newest(),
        Sort::Oldest => lang.sort_oldest(),
        Sort::MostViewed => lang.sort_most_viewed(),
        Sort::Trending => lang.sort_trending(),
    }
}

#[cfg(test)]
mod tests {
    use super::{GridSize, revealed_offset};
    use gpui_kit::px;

    #[test]
    fn a_focused_row_shows_with_an_edge_of_its_neighbours() {
        let offset = |from: f32, row| revealed_offset(px(from), row, px(200.), px(500.));
        assert_eq!(offset(0., 1), px(0.));
        assert_eq!(offset(0., 2), px(140.));
        assert_eq!(offset(1000., 4), px(760.));
        assert_eq!(offset(700., 4), px(700.));
        // A window shorter than the row shows its top.
        assert_eq!(revealed_offset(px(0.), 3, px(200.), px(150.)), px(600.));
    }

    #[test]
    fn the_video_at_the_top_stays_when_the_columns_change() {
        let (wide, narrow) = (GridSize::new(1220.), GridSize::new(800.));
        assert_eq!((wide.columns, narrow.columns), (4, 3));
        let close = |a: f32, b: f32| assert!((a - b).abs() < 0.1, "{a} {b}");
        // Video 12 starts row 4 of three columns and row 3 of four.
        let (offset, top) = narrow.same_place(&wide, narrow.row_height * 4., 0);
        close(offset, wide.row_height * 3.);
        assert_eq!(top, 12);
        let (offset, _) = wide.same_place(&narrow, offset + wide.row_height / 2., top);
        close(offset, narrow.row_height * 4.5);
        close(wide.same_place(&narrow, 0., 50).0, 0.);
        // Video 20 starts row 5 of four columns, but no row of three.
        let (mut offset, mut top) = (wide.row_height * 5., 0);
        for _ in 0..3 {
            (offset, top) = wide.same_place(&narrow, offset, top);
            close(offset, narrow.row_height * 6.);
            (offset, top) = narrow.same_place(&wide, offset, top);
            close(offset, wide.row_height * 5.);
        }
    }
}
