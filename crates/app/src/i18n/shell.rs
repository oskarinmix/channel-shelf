//! Strings of the sidebar and the feed.

super::strings! {
    app_name: "Channel Shelf", "Channel Shelf";
    all_videos: "All videos", "Todos los videos";
    favorite_channels: "Favorite channels", "Canales favoritos";
    favorite_videos: "Favorite videos", "Videos favoritos";
    tags: "Tags", "Etiquetas";
    watch_later: "Watch later", "Ver más tarde";
    watched: "Watched", "Vistos";
    hidden: "Hidden", "Ocultos";
    shell_library: "Library", "Biblioteca";
    shell_add_channels: "Add channels…", "Añadir canales…";
    shell_new_list: "New list…", "Nueva lista…";
    shell_new_list_here: "New list here…", "Nueva lista aquí…";
    shell_settings: "Settings…", "Ajustes…";
    library_options: "Library options", "Opciones de biblioteca";
    compact_sidebar: "Compact the sidebar", "Compactar la barra lateral";
    expand_sidebar: "Expand the sidebar", "Expandir la barra lateral";
    shell_import: "Import…", "Importar…";
    shell_export: "Export…", "Exportar…";
    export_everything: "Export everything…", "Exportar todo…";
    shell_rename: "Rename…", "Cambiar nombre…";
    shell_delete: "Delete…", "Eliminar…";
    edit_lists: "Edit lists…", "Editar listas…";
    edit_tags: "Edit tags…", "Editar etiquetas…";
    add_favorite_channel: "Add to favorite channels", "Añadir a canales favoritos";
    remove_favorite_channel: "Remove from favorite channels", "Quitar de canales favoritos";
    add_favorite_video: "Add to favorite videos", "Añadir a videos favoritos";
    remove_favorite_video: "Remove from favorite videos", "Quitar de videos favoritos";
    remove_from_list: "Remove from this list", "Quitar de esta lista";
    open_on_youtube: "Open on YouTube", "Abrir en YouTube";
    move_to: "Move to", "Mover a";
    cut_row: "Cut", "Cortar";
    copy_row: "Copy", "Copiar";
    paste_row: "Paste", "Pegar";
    expand_tree_row: "Expand", "Expandir";
    collapse_tree_row: "Collapse", "Contraer";
    tab_all: "All", "Todo";
    tab_videos: "Videos", "Videos";
    tab_shorts: "Shorts", "Shorts";
    tab_live: "Live", "En directo";
    sort_newest: "Newest", "Más recientes";
    sort_oldest: "Oldest", "Más antiguos";
    sort_most_viewed: "Most viewed", "Más vistos";
    sort_trending: "Trending", "En tendencia";
    sort_videos: "Sort videos", "Ordenar videos";
    search_videos: "Search videos or #tag", "Buscar videos o #etiqueta";
    clear_search: "Clear search", "Borrar búsqueda";
    shell_hide_watched: "Hide watched", "Ocultar vistos";
    refresh_videos: "Refresh", "Actualizar";
    refreshing_videos: "Refreshing", "Actualizando";
    shell_clear_history: "Clear history…", "Borrar historial…";
    short_label: "Short", "Short";
    live_label: "Live", "En directo";
    watched_label: "Watched", "Visto";
    channel_label: "Channel", "Canal";
    video_actions: "Video actions", "Acciones del video";
    mark_watched: "Mark as watched", "Marcar como visto";
    mark_unwatched: "Mark as unwatched", "Marcar como no visto";
    save_for_later: "Save to Watch later", "Guardar para ver más tarde";
    remove_from_later: "Remove from Watch later", "Quitar de Ver más tarde";
    hide_video: "Hide video", "Ocultar video";
    unhide_video: "Unhide video", "Mostrar video";
    copy_video_link: "Copy video link", "Copiar enlace del video";
    video_link_copied: "Video link copied", "Enlace del video copiado";
    open_channel_feed: "Open channel feed", "Ver videos del canal";
    loading_feed: "Loading videos", "Cargando videos";
    no_lists: "No lists yet", "Aún no hay listas";
    no_lists_help: "Create a list to group the YouTube channels you follow.", "Crea una lista para agrupar los canales de YouTube que sigues.";
    no_channels: "No channels in this list", "Esta lista no tiene canales";
    no_channels_help: "Add a channel to see its videos here.", "Añade un canal para ver sus videos aquí.";
    no_matches: "No matching videos", "No hay videos que coincidan";
    no_matches_help: "Try a different search or change the filters.", "Prueba otra búsqueda o cambia los filtros.";
    no_later: "Nothing saved for later", "No hay videos guardados para más tarde";
    no_later_help: "Save a video for later to see it here.", "Guarda un video para más tarde y aparecerá aquí.";
    no_favorite_channels: "No videos from favorite channels", "No hay videos de canales favoritos";
    no_favorite_channels_help: "Star a channel to see its videos here.", "Marca un canal con la estrella para ver sus videos aquí.";
    no_favorite_videos: "No favorite videos", "No hay videos favoritos";
    no_favorite_videos_help: "Star a video to keep it here.", "Marca un video con la estrella para guardarlo aquí.";
    no_watched: "No watch history", "No hay historial";
    no_watched_help: "Videos you open or mark as watched appear here.", "Aquí aparecen los videos que abres o marcas como vistos.";
    no_hidden: "No hidden videos", "No hay videos ocultos";
    no_hidden_help: "Videos you hide from your feeds appear here.", "Aquí aparecen los videos que ocultas de tus listas.";
    no_videos: "No videos yet", "Aún no hay videos";
    no_videos_help: "Refresh to check for videos from your channels.", "Actualiza para buscar videos de tus canales.";
    database_unavailable: "Couldn’t open the library", "No se pudo abrir la biblioteca";
    database_help: "Check that Channel Shelf can access its data folder, then reopen the app.", "Comprueba que Channel Shelf puede acceder a su carpeta de datos y vuelve a abrir la aplicación.";
    data_path_missing: "The system data folder is unavailable.", "La carpeta de datos del sistema no está disponible.";
    refresh_finished: "Refresh complete", "Actualización completada";
    no_new_videos: "No new videos", "No hay videos nuevos";
    api_refresh_issue: "YouTube API problem", "Problema con la API de YouTube";
    export_name: "channel-shelf", "channel-shelf";
}

impl super::Lang {
    pub fn video_count(self, count: usize) -> String {
        if count == 1 {
            return "1 video".to_string();
        }
        format!("{count} videos")
    }

    pub fn new_video_count(self, count: usize) -> String {
        match (self, count) {
            (_, 0) => self.no_new_videos().to_string(),
            (Self::En, 1) => "1 new video".to_string(),
            (Self::Es, 1) => "1 video nuevo".to_string(),
            (Self::En, count) => format!("{count} new videos"),
            (Self::Es, count) => format!("{count} videos nuevos"),
        }
    }

    /// Names the first few channels and counts the rest.
    pub fn failed_channels(self, channels: &[&str]) -> String {
        const NAMED: usize = 5;
        let rest = channels.len().saturating_sub(NAMED);
        let mut names = channels[..channels.len() - rest].join(", ");
        if rest > 0 {
            names += &match self {
                Self::En => format!(" and {rest} more"),
                Self::Es => format!(" y {rest} más"),
            };
        }
        let channels = names;
        match self {
            Self::En => format!("Couldn’t refresh {channels}."),
            Self::Es => format!("No se pudieron actualizar estos canales: {channels}."),
        }
    }

    pub fn refresh_progress(self, done: usize, total: usize) -> String {
        if total == 0 {
            return self.refreshing_videos().to_string();
        }
        match self {
            Self::En => format!("Refreshing {done} of {total}"),
            Self::Es => format!("Actualizando {done} de {total}"),
        }
    }

    pub fn views_as_of(self, views: &str, date: &str) -> String {
        match self {
            Self::En => format!("{views} (as of {date})"),
            Self::Es => format!("{views} (al {date})"),
        }
    }

    pub fn channel_copied(self, channel: &str) -> String {
        match self {
            Self::En => format!("Copied {channel}"),
            Self::Es => format!("Se copió {channel}"),
        }
    }

    pub fn channel_moved_to(self, channel: &str, list: &str) -> String {
        match self {
            Self::En => format!("Moved {channel} to {list}"),
            Self::Es => format!("Se movió {channel} a {list}"),
        }
    }

    pub fn channel_copied_to(self, channel: &str, list: &str) -> String {
        match self {
            Self::En => format!("Copied {channel} to {list}"),
            Self::Es => format!("Se copió {channel} a {list}"),
        }
    }

    pub fn channel_already_in(self, channel: &str, list: &str) -> String {
        match self {
            Self::En => format!("{channel} is already in {list}"),
            Self::Es => format!("{channel} ya está en {list}"),
        }
    }

    pub fn channel_gone(self, channel: &str) -> String {
        match self {
            Self::En => format!("{channel} or one of its lists is no longer there."),
            Self::Es => format!("{channel} o una de sus listas ya no está."),
        }
    }

    pub fn scope_toggle_label(self, expanded: bool, name: &str) -> String {
        let action = if expanded {
            self.collapse_tree_row()
        } else {
            self.expand_tree_row()
        };
        format!("{action} {name}")
    }
}
