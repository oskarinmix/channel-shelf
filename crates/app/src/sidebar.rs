use crate::{
    brand, dialogs,
    i18n::Lang,
    motion,
    shell::Shell,
    state::AppState,
    transfer::{
        CHANNEL_CONTEXT, ChannelRef, CopyChannel, CutChannel, DragPreview, LIST_CONTEXT,
        PasteChannel, list_labels,
    },
};
use channel_shelf_core::{
    Category, Channel, List, Scope, Tag, TagTarget, is_channel_id, share::ExportScope,
    store::Transfer, trusted_avatar,
};
use gpui_kit::{
    assets::IconName,
    base::{self, MotionReveal},
    component::{
        ActiveTheme, Icon, Selectable, Sizable, StyledExt,
        button::{Button, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
        scroll::ScrollableElement,
    },
    prelude::FluentBuilder,
    *,
};

pub const SIDEBAR_WIDTH: f32 = 236.;

impl Shell {
    pub(crate) fn sidebar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lang = Lang::get(cx);
        let state = self.state.read(cx);
        let library = state.library.clone();
        let tags = state.tags.clone();
        let scope = state.query.scope.clone();
        let theme = cx.theme().clone();
        let menu_state = self.state.clone();
        div()
            .v_flex()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .h(px(62.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap(px(9.))
                            .child(brand::symbol(px(30.), theme.sidebar_primary))
                            .child(div().text_size(px(18.)).font_bold().child(lang.app_name())),
                    )
                    .child(
                        Button::new("library-options")
                            .small()
                            .custom(brand::sidebar_button(cx))
                            .icon(IconName::Ellipsis)
                            .accessibility_label(lang.library_options())
                            .tooltip(lang.library_options())
                            .dropdown_menu(move |menu, _, _| {
                                let import = menu_state.clone();
                                let export = menu_state.clone();
                                menu.item(
                                    PopupMenuItem::new(lang.shell_import())
                                        .icon(IconName::Upload)
                                        .on_click(move |_, window, cx| {
                                            dialogs::import(&import, window, cx)
                                        }),
                                )
                                .item(
                                    PopupMenuItem::new(lang.export_everything())
                                        .icon(IconName::Download)
                                        .on_click(move |_, window, cx| {
                                            dialogs::export(
                                                &export,
                                                ExportScope::All,
                                                lang.export_name(),
                                                window,
                                                cx,
                                            )
                                        }),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .image_cache(self.avatars.clone())
                            .id("library-navigation")
                            .test_support()
                            .v_flex()
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.sidebar_scroll)
                            .on_drag_move(cx.listener(
                                |this, event: &DragMoveEvent<ChannelRef>, _, cx| {
                                    this.scroll_for_drag(event, cx)
                                },
                            ))
                            .px_3()
                            .pb_4()
                            .gap(px(2.))
                            .child(self.fixed_row(
                                ("all-videos", lang.all_videos(), IconName::LayoutGrid),
                                Scope::All,
                                &scope,
                                window,
                                cx,
                            ))
                            .child(self.favorite_channels_node(&scope, lang, window, cx))
                            .child(self.fixed_row(
                                (
                                    "favorite-videos",
                                    lang.favorite_videos(),
                                    IconName::SquareStar,
                                ),
                                Scope::FavoriteVideos,
                                &scope,
                                window,
                                cx,
                            ))
                            .when(!library.is_empty(), |nav| {
                                nav.child(section_header(lang.shell_library(), cx))
                                    .children(library.iter().map(|category| {
                                        self.category_node(category, &scope, lang, window, cx)
                                    }))
                            })
                            .when(!tags.is_empty(), |nav| {
                                nav.child(section_header(lang.tags(), cx)).children(
                                    tags.iter()
                                        .map(|tag| self.tag_row(tag, &scope, lang, window, cx)),
                                )
                            })
                            .child(
                                div()
                                    .my_3()
                                    .mx_2()
                                    .border_t_1()
                                    .border_color(theme.sidebar_border),
                            )
                            .child(self.fixed_row(
                                ("watch-later", lang.watch_later(), IconName::Bookmark),
                                Scope::WatchLater,
                                &scope,
                                window,
                                cx,
                            ))
                            .child(self.fixed_row(
                                ("watched", lang.watched(), IconName::Clock),
                                Scope::Watched,
                                &scope,
                                window,
                                cx,
                            ))
                            .child(self.fixed_row(
                                ("hidden", lang.hidden(), IconName::EyeOff),
                                Scope::Hidden,
                                &scope,
                                window,
                                cx,
                            )),
                    )
                    .vertical_scrollbar(&self.sidebar_scroll),
            )
            .child(
                div()
                    .v_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .p_3()
                    .border_t_1()
                    .border_color(theme.sidebar_border)
                    .child(
                        Button::new("add-channels")
                            .primary()
                            .w_full()
                            .font_bold()
                            .label(lang.shell_add_channels())
                            .icon(IconName::Plus)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_channels(window, cx)),
                            ),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_1()
                            .child(
                                Button::new("new-list")
                                    .small()
                                    .custom(brand::sidebar_button(cx))
                                    .flex_1()
                                    .label(lang.shell_new_list())
                                    .icon(IconName::ListPlus)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| {
                                            this.new_list(window, cx)
                                        }),
                                    ),
                            )
                            .child(
                                Button::new("settings")
                                    .small()
                                    .custom(brand::sidebar_button(cx))
                                    .icon(IconName::Settings)
                                    .accessibility_label(lang.shell_settings())
                                    .tooltip(lang.shell_settings())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        dialogs::settings(&this.state, window, cx)
                                    })),
                            ),
                    ),
            )
    }

    fn fixed_row(
        &self,
        (id, label, icon): (impl Into<ElementId>, impl Into<SharedString>, IconName),
        scope: Scope,
        current: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        nav_row(id, &scope == current, 8., window, cx).child(nav_button(
            label.into(),
            scope_icon(icon, &scope == current, cx),
            cx.listener(move |this, _, window, cx| {
                this.select_scope(scope.clone(), None, window, cx);
            }),
            cx,
        ))
    }

    /// The combined feed's row, which unfolds to the channels in it: a
    /// favourite may be in no list, so this can be its only row.
    fn favorite_channels_node(
        &self,
        current: &Scope,
        lang: Lang,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let favorites = self.state.read(cx).favorites.clone();
        let name = lang.favorite_channels();
        let open = !self.favorites_collapsed;
        let reveal_id = SharedString::from("favorite-channel-rows");
        let channels = motion::reveal(reveal_id.clone(), open, window, cx)
            .filter(|_| !favorites.is_empty())
            .map(|progress| {
                let channels = favorites
                    .iter()
                    .map(|channel| self.favorite_row(channel, current, lang, window, cx));
                revealed(reveal_id, progress, channels)
            });
        let row = self
            .fixed_row(
                ("favorite-channels", name, IconName::Star),
                Scope::FavoriteChannels,
                current,
                window,
                cx,
            )
            .when(!favorites.is_empty(), |row| {
                row.child(disclosure(open, name, lang, cx).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.favorites_collapsed = !this.favorites_collapsed;
                        cx.notify();
                    },
                )))
            });
        div()
            .v_flex()
            .child(row)
            .children(channels)
            .into_any_element()
    }

    fn favorite_row(
        &self,
        channel: &Channel,
        current: &Scope,
        lang: Lang,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = Scope::Channel(channel.id.clone());
        let title = channel.title.clone();
        let menu_channel = channel.clone();
        let menu_state = self.state.clone();
        nav_row(
            SharedString::from(format!("favorite-{}", channel.id)),
            &scope == current,
            22.,
            window,
            cx,
        )
        .child(nav_button(
            title.clone().into(),
            avatar(channel, cx),
            cx.listener(move |this, _, window, cx| {
                this.select_scope(scope.clone(), Some(title.clone()), window, cx);
            }),
            cx,
        ))
        .context_menu(move |menu, _, _| {
            let menu = channel_items(menu, &menu_state, &menu_channel, lang).separator();
            menu.item(youtube_item(&menu_channel.id, lang))
        })
        .into_any_element()
    }

    fn tag_row(
        &self,
        tag: &Tag,
        current: &Scope,
        lang: Lang,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tag.id;
        let name = tag.name.clone();
        let menu_state = self.state.clone();
        self.fixed_row(
            (
                SharedString::from(format!("tag-{id}")),
                name.clone(),
                IconName::Tag,
            ),
            Scope::Tag(id),
            current,
            window,
            cx,
        )
        .context_menu(move |menu, _, _| {
            let (rename, delete) = (menu_state.clone(), menu_state.clone());
            let (rename_name, delete_name) = (name.clone(), name.clone());
            menu.item(
                PopupMenuItem::new(lang.shell_rename()).on_click(move |_, window, cx| {
                    dialogs::rename_tag(&rename, id, &rename_name, window, cx)
                }),
            )
            .separator()
            .item(
                PopupMenuItem::new(lang.shell_delete())
                    .icon(IconName::Trash)
                    .danger()
                    .on_click(move |_, window, cx| {
                        dialogs::delete_tag(&delete, id, &delete_name, window, cx)
                    }),
            )
        })
        .into_any_element()
    }

    fn category_node(
        &self,
        category: &Category,
        current: &Scope,
        lang: Lang,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = category.id;
        let name = category.name.clone();
        let open = !self.collapsed_categories.contains(&id);
        let menu_state = self.state.clone();
        let reveal_id = SharedString::from(format!("category-lists-{id}"));
        let lists = motion::reveal(reveal_id.clone(), open, window, cx)
            .filter(|_| !category.lists.is_empty())
            .map(|progress| {
                let lists = category
                    .lists
                    .iter()
                    .map(|list| self.list_node(list, current, lang, window, cx));
                revealed(reveal_id, progress, lists)
            });
        div()
            .v_flex()
            .child(
                nav_row(
                    SharedString::from(format!("category-{id}")),
                    *current == Scope::Category(id),
                    8.,
                    window,
                    cx,
                )
                .child(nav_button(
                    name.clone().into(),
                    scope_icon(IconName::Folder, *current == Scope::Category(id), cx),
                    cx.listener(move |this, _, window, cx| {
                        this.select_scope(Scope::Category(id), None, window, cx);
                    }),
                    cx,
                ))
                .child(disclosure(open, &name, lang, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        toggle(&mut this.collapsed_categories, id);
                        cx.notify();
                    },
                )))
                .context_menu(move |menu, _, _| {
                    collection_menu(menu, &menu_state, Collection::Category(id), &name, lang)
                }),
            )
            .children(lists)
            .into_any_element()
    }

    fn list_node(
        &self,
        list: &List,
        current: &Scope,
        lang: Lang,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = list.id;
        let name = list.name.clone();
        let open = !self.collapsed_lists.contains(&id);
        let menu_state = self.state.clone();
        let shell = cx.entity().downgrade();
        // Hovering any row of the list during a drag highlights the list's row.
        let drop_group = SharedString::from(format!("drop-list-{id}"));
        let drop_highlight = cx.theme().sidebar_primary.opacity(0.28);
        let reveal_id = SharedString::from(format!("list-channels-{id}"));
        let channels = motion::reveal(reveal_id.clone(), open, window, cx)
            .filter(|_| !list.channels.is_empty())
            .map(|progress| {
                let channels = list
                    .channels
                    .iter()
                    .map(|channel| self.channel_row(id, channel, current, lang, window, cx));
                revealed(reveal_id, progress, channels)
            });
        let row = nav_row(
            SharedString::from(format!("list-{id}")),
            *current == Scope::List(id),
            22.,
            window,
            cx,
        )
        .can_drop(move |dragged, _, _| {
            dragged
                .downcast_ref::<ChannelRef>()
                .is_some_and(|dragged| dragged.list != id)
        })
        .group_drag_over::<ChannelRef>(drop_group.clone(), move |style| style.bg(drop_highlight))
        .child(nav_button(
            name.clone().into(),
            scope_icon(IconName::ListVideo, *current == Scope::List(id), cx),
            cx.listener(move |this, _, window, cx| {
                this.select_scope(Scope::List(id), None, window, cx);
            }),
            cx,
        ))
        .when(!list.channels.is_empty(), |row| {
            row.child(disclosure(open, &name, lang, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    toggle(&mut this.collapsed_lists, id);
                    cx.notify();
                },
            )))
        })
        .context_menu(move |menu, _, cx| {
            let paste = paste_item(&shell, id, lang, cx);
            let menu = menu.item(paste).separator();
            collection_menu(menu, &menu_state, Collection::List(id), &name, lang)
        });
        div()
            .v_flex()
            .group(drop_group)
            .on_drop(cx.listener(move |this, dragged: &ChannelRef, window, cx| {
                this.drop_channel(dragged, id, window, cx)
            }))
            .child(paste_target(LIST_CONTEXT, id, cx).child(row))
            .children(channels)
            .into_any_element()
    }

    fn channel_row(
        &self,
        list: i64,
        channel: &Channel,
        current: &Scope,
        lang: Lang,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = Scope::Channel(channel.id.clone());
        let title = channel.title.clone();
        let menu_channel = channel.clone();
        let menu_state = self.state.clone();
        let shell = cx.entity().downgrade();
        let entry = ChannelRef {
            channel: channel.id.clone(),
            title: channel.title.clone().into(),
            list,
        };
        let cut = self.clipboard.as_ref().is_some_and(|(cut, transfer)| {
            *transfer == Transfer::Move && cut.list == list && cut.channel == channel.id
        });
        let row_id = SharedString::from(format!("channel-{list}-{}", channel.id));
        let row = nav_row(row_id.clone(), &scope == current, 36., window, cx)
            .group(row_id.clone())
            .when(cut, |row| row.opacity(0.45))
            .on_drag(entry.clone(), |dragged, grab, _, cx| {
                cx.new(|_| DragPreview::new(dragged, grab))
            })
            .child(nav_button(
                title.clone().into(),
                avatar(channel, cx),
                cx.listener(move |this, _, window, cx| {
                    this.select_scope(scope.clone(), Some(title.clone()), window, cx);
                }),
                cx,
            ))
            .child(self.favorite_star(channel, row_id, lang, cx))
            .context_menu({
                let entry = entry.clone();
                move |menu, window, cx| {
                    let remove_state = menu_state.clone();
                    let remove_id = menu_channel.id.clone();
                    let menu = channel_items(menu, &menu_state, &menu_channel, lang)
                        .item(PopupMenuItem::new(lang.remove_from_list()).on_click(
                            move |_, _, cx| {
                                let id = remove_id.clone();
                                remove_state.update(cx, |state, cx| {
                                    state.change(move |store| store.remove_channel(list, &id), cx)
                                });
                            },
                        ))
                        .separator();
                    transfer_menu(menu, (&menu_state, &shell), &entry, lang, window, cx)
                        .separator()
                        .item(youtube_item(&menu_channel.id, lang))
                }
            });
        let cut_entry = entry.clone();
        paste_target(CHANNEL_CONTEXT, list, cx)
            .on_action(cx.listener(move |this, _: &CutChannel, window, cx| {
                this.clip_channel(cut_entry.clone(), Transfer::Move, window, cx)
            }))
            .on_action(cx.listener(move |this, _: &CopyChannel, window, cx| {
                this.clip_channel(entry.clone(), Transfer::Copy, window, cx)
            }))
            .child(row)
            .into_any_element()
    }

    /// The star at the end of a channel row. Out of sight on the others, so
    /// that only the favourites stand out; `row` is the group that shows it.
    fn favorite_star(
        &self,
        channel: &Channel,
        row: SharedString,
        lang: Lang,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let on = channel.favorite_at.is_some();
        let label = favorite_label(on, lang);
        let id = channel.id.clone();
        let state = self.state.clone();
        let (icon, color) = if on {
            (IconName::StarFill, cx.theme().sidebar_primary)
        } else {
            (IconName::Star, quiet(cx))
        };
        let button = Button::new("favorite")
            .xsmall()
            .custom(brand::sidebar_button(cx).foreground(color))
            .icon(icon)
            .accessibility_label(label)
            .tooltip(label)
            .when(!on, |button| {
                button
                    .opacity(0.)
                    .group_hover(row, |style| style.opacity(1.))
                    .focus_visible(|style| style.opacity(1.))
            })
            .on_click(move |_, _, cx| {
                let id = id.clone();
                state.update(cx, |state, cx| state.set_favorite_channel(id, !on, cx));
            });
        div()
            .flex_shrink_0()
            // Kept from the row, which would take the press as a drag's start.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button)
    }
}

pub(crate) fn favorite_label(on: bool, lang: Lang) -> &'static str {
    if on {
        lang.remove_favorite_channel()
    } else {
        lang.add_favorite_channel()
    }
}

pub(crate) fn edit_channel_tags(
    state: &Entity<AppState>,
    channel: &Channel,
    window: &mut Window,
    cx: &mut App,
) {
    let target = TagTarget::Channel(channel.id.clone());
    dialogs::edit_tags(state, target, &channel.title, &channel.tags, window, cx);
}

/// What every menu of a channel starts with.
fn channel_items(
    menu: PopupMenu,
    state: &Entity<AppState>,
    channel: &Channel,
    lang: Lang,
) -> PopupMenu {
    let on = channel.favorite_at.is_some();
    let (favorite_state, id) = (state.clone(), channel.id.clone());
    let (tags_state, tagged) = (state.clone(), channel.clone());
    let (lists_state, listed) = (state.clone(), channel.clone());
    menu.item(
        PopupMenuItem::new(favorite_label(on, lang))
            .icon(if on {
                IconName::StarOff
            } else {
                IconName::Star
            })
            .on_click(move |_, _, cx| {
                let id = id.clone();
                favorite_state.update(cx, |state, cx| state.set_favorite_channel(id, !on, cx));
            }),
    )
    .item(
        PopupMenuItem::new(lang.edit_tags())
            .icon(IconName::Tag)
            .on_click(move |_, window, cx| edit_channel_tags(&tags_state, &tagged, window, cx)),
    )
    .item(
        PopupMenuItem::new(lang.edit_lists()).on_click(move |_, window, cx| {
            dialogs::edit_channel_lists(&lists_state, &listed, window, cx)
        }),
    )
}

fn youtube_item(id: &str, lang: Lang) -> PopupMenuItem {
    let id = id.to_owned();
    PopupMenuItem::new(lang.open_on_youtube())
        .icon(IconName::ExternalLink)
        .on_click(move |_, _, cx| {
            if is_channel_id(&id) {
                cx.open_url(&format!("https://www.youtube.com/channel/{id}"));
            }
        })
}

/// Wraps a row, so that its keys exist only while the row has focus and the
/// row's menu can show them.
fn paste_target(context: &'static str, list: i64, cx: &mut Context<Shell>) -> Div {
    div()
        .flex_shrink_0()
        .key_context(context)
        .on_action(cx.listener(move |this, _: &PasteChannel, _, cx| this.paste_channel(list, cx)))
}

fn paste_item(shell: &WeakEntity<Shell>, list: i64, lang: Lang, cx: &App) -> PopupMenuItem {
    let empty = shell
        .upgrade()
        .is_none_or(|shell| shell.read(cx).clipboard.is_none());
    let shell = shell.clone();
    PopupMenuItem::new(lang.paste_row())
        .action(Box::new(PasteChannel))
        .disabled(empty)
        .on_click(move |_, _, cx| {
            shell
                .update(cx, |shell, cx| shell.paste_channel(list, cx))
                .ok();
        })
}

/// Move to, Cut, Copy and Paste for a channel row.
fn transfer_menu(
    menu: PopupMenu,
    (state, shell): (&Entity<AppState>, &WeakEntity<Shell>),
    entry: &ChannelRef,
    lang: Lang,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let mut others = list_labels(&state.read(cx).library);
    others.retain(|(id, _)| *id != entry.list);
    let menu = if others.is_empty() {
        menu.item(PopupMenuItem::new(lang.move_to()).disabled(true))
    } else {
        let (shell, entry) = (shell.clone(), entry.clone());
        menu.submenu(lang.move_to(), window, cx, move |menu, _, _| {
            others
                .iter()
                .fold(menu.scrollable(true), |menu, (id, name)| {
                    let (id, shell, entry) = (*id, shell.clone(), entry.clone());
                    menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                        shell
                            .update(cx, |shell, cx| {
                                shell.transfer_channel(entry.clone(), id, Transfer::Move, cx)
                            })
                            .ok();
                    }))
                })
        })
    };
    let clip = |label, action: Box<dyn Action>, transfer| {
        let (shell, entry) = (shell.clone(), entry.clone());
        PopupMenuItem::new(label)
            .action(action)
            .on_click(move |_, window, cx| {
                shell
                    .update(cx, |shell, cx| {
                        shell.clip_channel(entry.clone(), transfer, window, cx)
                    })
                    .ok();
            })
    };
    menu.item(clip(lang.cut_row(), Box::new(CutChannel), Transfer::Move))
        .item(clip(lang.copy_row(), Box::new(CopyChannel), Transfer::Copy))
        .item(paste_item(shell, entry.list, lang, cx))
}

/// The rows under a category, list or the favourites, clipped to `progress` of their height.
/// The space above the first one is inside, so it closes with them.
fn revealed(
    id: SharedString,
    progress: f32,
    rows: impl Iterator<Item = AnyElement>,
) -> MotionReveal {
    let rows = div()
        .v_flex()
        .w_full()
        .pt(px(2.))
        .gap(px(2.))
        .children(rows);
    MotionReveal::new(id, progress, rows.into_any_element())
}

fn section_header(label: &'static str, cx: &App) -> Div {
    div()
        .mt_4()
        .mb_1()
        .px_2()
        .text_xs()
        .font_semibold()
        .text_color(quiet(cx))
        .child(label)
}

fn nav_row(
    id: impl Into<ElementId>,
    selected: bool,
    indent: f32,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let highlight = motion::toggle(
        ElementId::NamedChild(id.clone().into(), "selected".into()),
        selected,
        motion::FAST,
        window,
        cx,
    );
    let theme = cx.theme();
    let selected_bg = theme.sidebar_accent;
    div()
        .id(id)
        .aria_selected(selected)
        .h_flex()
        .items_center()
        .w_full()
        .h(px(34.))
        .flex_shrink_0()
        .pl(px(indent))
        .pr_1()
        .relative()
        .rounded(px(8.))
        .when(highlight > 0.0, |row| {
            row.bg(selected_bg.opacity(highlight)).child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(8.))
                    .bottom(px(8.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(theme.sidebar_primary.opacity(highlight)),
            )
        })
        .when(selected, |row| {
            row.text_color(theme.sidebar_accent_foreground).font_bold()
        })
        .when(!selected, |row| {
            row.hover(move |style| style.bg(selected_bg.opacity(0.55)))
        })
}

fn scope_icon(icon: IconName, selected: bool, cx: &App) -> AnyElement {
    Icon::new(icon)
        .size(px(16.))
        .text_color(if selected {
            cx.theme().sidebar_primary
        } else {
            quiet(cx)
        })
        .into_any_element()
}

fn nav_button(
    label: SharedString,
    icon: AnyElement,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    // The usual ring colour is too dark for the sidebar in the light theme.
    let ring = cx.theme().sidebar_primary;
    // The kit's button, because it scrolls into view when Tab reaches it.
    base::Button::new("scope")
        .accessibility_label(label.clone())
        .justify_start()
        .line_height(relative(1.5))
        .h_full()
        .flex_1()
        .min_w_0()
        .gap_2()
        .pr_2()
        .rounded(px(7.))
        .border_1()
        .border_color(ring.opacity(0.))
        .focus_visible(move |style| style.border_color(ring))
        .cursor_pointer()
        .on_click(on_click)
        .child(div().flex_shrink_0().child(icon))
        .child(div().text_sm().truncate().child(label))
        .into_any_element()
}

fn disclosure(open: bool, name: &str, lang: Lang, cx: &App) -> Button {
    let label = lang.scope_toggle_label(open, name);
    Button::new("expand")
        .xsmall()
        .custom(brand::sidebar_button(cx).foreground(quiet(cx)))
        .icon(if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .selected(false)
        .flex_shrink_0()
        .accessibility_label(label)
}

/// Secondary text on the sidebar.
fn quiet(cx: &App) -> Hsla {
    cx.theme().sidebar_foreground.opacity(0.66)
}

fn toggle(collapsed: &mut std::collections::HashSet<i64>, id: i64) {
    if !collapsed.remove(&id) {
        collapsed.insert(id);
    }
}

fn avatar(channel: &Channel, cx: &App) -> AnyElement {
    let initials: String = channel
        .title
        .split_whitespace()
        .take(2)
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect();
    let theme = cx.theme();
    div()
        .relative()
        .h_flex()
        .items_center()
        .justify_center()
        .size(px(21.))
        .rounded_full()
        .overflow_hidden()
        .bg(theme.sidebar_border)
        .text_color(theme.sidebar_foreground)
        .text_size(px(9.))
        .font_semibold()
        .child(initials)
        .children(
            channel
                .avatar_url
                .as_deref()
                .and_then(trusted_avatar)
                .map(|url| {
                    img(url)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded_full()
                        .object_fit(ObjectFit::Cover)
                }),
        )
        .into_any_element()
}

#[derive(Clone, Copy)]
enum Collection {
    Category(i64),
    List(i64),
}

fn collection_menu(
    menu: PopupMenu,
    state: &Entity<AppState>,
    collection: Collection,
    name: &str,
    lang: Lang,
) -> PopupMenu {
    let create = state.clone();
    let rename = state.clone();
    let export = state.clone();
    let delete = state.clone();
    let rename_name = name.to_owned();
    let export_name = name.to_owned();
    let delete_name = name.to_owned();
    let create_label = match collection {
        Collection::Category(_) => lang.shell_new_list_here(),
        Collection::List(_) => lang.shell_add_channels(),
    };
    menu.item(
        PopupMenuItem::new(create_label)
            .icon(IconName::Plus)
            .on_click(move |_, window, cx| match collection {
                Collection::Category(id) => dialogs::new_list(&create, Some(id), window, cx),
                Collection::List(id) => dialogs::add_channels(&create, Some(id), window, cx),
            }),
    )
    .item(
        PopupMenuItem::new(lang.shell_rename()).on_click(move |_, window, cx| match collection {
            Collection::Category(id) => {
                dialogs::rename_category(&rename, id, &rename_name, window, cx)
            }
            Collection::List(id) => dialogs::rename_list(&rename, id, &rename_name, window, cx),
        }),
    )
    .item(
        PopupMenuItem::new(lang.shell_export())
            .icon(IconName::Download)
            .on_click(move |_, window, cx| {
                let scope = match collection {
                    Collection::Category(id) => ExportScope::Category(id),
                    Collection::List(id) => ExportScope::List(id),
                };
                dialogs::export(&export, scope, &export_name, window, cx);
            }),
    )
    .separator()
    .item(
        PopupMenuItem::new(lang.shell_delete())
            .icon(IconName::Trash)
            .danger()
            .on_click(move |_, window, cx| match collection {
                Collection::Category(id) => {
                    dialogs::delete_category(&delete, id, &delete_name, window, cx)
                }
                Collection::List(id) => dialogs::delete_list(&delete, id, &delete_name, window, cx),
            }),
    )
}
