//! Strings of the dialogs, plus error messages.

use super::Lang;

super::strings! {
    cancel: "Cancel", "Cancelar";
    save: "Save", "Guardar";
    close: "Close", "Cerrar";

    add_channels_title: "Add channels", "Añadir canales";
    add_channels_submit: "Add channels", "Añadir canales";
    handles_label: "Handles or links", "Identificadores o enlaces";
    handles_placeholder: "@handle, channel link or video link. One per line.", "@identificador, enlace de canal o de video. Uno por línea.";
    handles_hint: "Ctrl+Enter or ⌘+Enter adds them.", "Ctrl+Intro o ⌘+Intro los añade.";
    handles_empty: "Paste at least one handle or link.", "Pega al menos un identificador o enlace.";
    target_lists: "Add to these lists", "Añadir a estas listas";
    pick_a_list: "Choose at least one list.", "Elige al menos una lista.";
    first_list: "You have no lists yet. Name your first one.", "Aún no tienes listas. Ponle nombre a la primera.";
    search_label: "Search by name", "Buscar por nombre";
    search_placeholder: "Channel name", "Nombre del canal";
    search: "Search", "Buscar";
    search_empty: "No channels found.", "No se encontraron canales.";
    add: "Add", "Añadir";
    added_mark: "Added", "Añadido";
    takeout: "Import Google Takeout CSV…", "Importar CSV de Google Takeout…";
    takeout_hint: "The subscriptions.csv file from your YouTube data.", "El archivo subscriptions.csv de tus datos de YouTube.";
    takeout_none: "No channels found in that file.", "No se encontraron canales en ese archivo.";

    new_list_title: "New list", "Nueva lista";
    create: "Create", "Crear";
    list_name: "List name", "Nombre de la lista";
    list_name_placeholder: "For example, Rust", "Por ejemplo, Rust";
    category: "Category", "Categoría";
    category_placeholder: "For example, Programming", "Por ejemplo, Programación";
    category_hint: "Pick one below or type a new one.", "Elige una abajo o escribe una nueva.";
    duplicate_list: "That category already has a list with this name.", "Esa categoría ya tiene una lista con este nombre.";
    duplicate_category: "There is already a category with this name.", "Ya existe una categoría con este nombre.";

    rename_category_title: "Rename category", "Cambiar nombre de la categoría";
    rename_list_title: "Rename list", "Cambiar nombre de la lista";
    name: "Name", "Nombre";

    delete_category_title: "Delete category?", "¿Eliminar categoría?";
    delete_list_title: "Delete list?", "¿Eliminar lista?";
    delete: "Delete", "Eliminar";
    delete_keeps: "Channels that are in no other list and are not favorites are removed. Videos you marked (watched, hidden, watch later or favorite) or tagged are kept.", "Se quitan los canales que no estén en ninguna otra lista ni sean favoritos. Los videos que marcaste (vistos, ocultos, para ver más tarde o favoritos) o etiquetaste se conservan.";

    edit_tags_title: "Tags", "Etiquetas";
    tag_input_label: "Add tags", "Añadir etiquetas";
    tag_placeholder: "For example, rust, tutorial", "Por ejemplo, rust, tutorial";
    tag_hint: "Separate several tags with commas. Press Enter to add them.", "Separa varias etiquetas con comas. Pulsa Intro para añadirlas.";
    tags_in_use: "Your tags", "Tus etiquetas";
    no_tags_yet: "No tags yet", "Sin etiquetas";
    rename_tag_title: "Rename tag", "Cambiar nombre de la etiqueta";
    duplicate_tag: "There is already a tag with this name.", "Ya existe una etiqueta con este nombre.";
    delete_tag_title: "Delete tag?", "¿Eliminar etiqueta?";

    edit_lists_title: "Lists for this channel", "Listas de este canal";
    no_lists_yet: "There are no lists yet. Create one first.", "Aún no hay listas. Crea una primero.";
    leaves_every_list: "With no list checked the channel is removed. Videos you marked or tagged are kept.", "Sin ninguna lista marcada, el canal se quita. Los videos que marcaste o etiquetaste se conservan.";
    leaves_every_list_favorite: "With no list checked the channel stays in Favorite channels.", "Sin ninguna lista marcada, el canal sigue en Canales favoritos.";

    clear_history_title: "Clear watched history?", "¿Borrar el historial de vistos?";
    clear_history_body: "Every watched mark is forgotten. Your other marks, favorites and tags are kept.", "Se olvidan todas las marcas de visto. Tus demás marcas, favoritos y etiquetas se conservan.";
    clear: "Clear history", "Borrar historial";

    settings_title: "Settings", "Ajustes";
    language: "Language", "Idioma";
    theme: "Theme", "Tema";
    theme_system: "System", "Sistema";
    theme_light: "Light", "Claro";
    theme_dark: "Dark", "Oscuro";
    api_key: "YouTube API key (optional)", "Clave de API de YouTube (opcional)";
    api_key_explained: "Channel Shelf works without a key. With your own key you also get full channel history, video durations, refreshed view counts and channel search by name.", "Channel Shelf funciona sin clave. Con tu propia clave tienes además el historial completo de los canales, la duración de los videos, visualizaciones actualizadas y la búsqueda de canales por nombre.";
    api_key_storage: "The key is stored on this computer without encryption. It is never included in exports or backups.", "La clave se guarda en este equipo sin cifrar. Nunca se incluye en exportaciones ni copias de seguridad.";
    api_key_create: "How to create a key", "Cómo crear una clave";
    api_key_saved: "A key is saved. Paste another one to replace it.", "Hay una clave guardada. Pega otra para reemplazarla.";
    api_key_works: "The key works and was saved.", "La clave funciona y se guardó.";
    api_key_removed: "The key was removed.", "Se quitó la clave.";
    api_key_empty: "Paste a key first.", "Pega primero una clave.";
    test_and_save: "Test and save", "Probar y guardar";
    remove_key: "Remove key", "Quitar clave";
    data: "Your data", "Tus datos";
    data_hint: "A full backup includes your lists, favorites, tags and the videos you marked.", "Una copia completa incluye tus listas, favoritos, etiquetas y los videos que marcaste.";
    back_up: "Back up…", "Hacer copia…";
    restore: "Restore…", "Restaurar…";
    updates: "Updates", "Actualizaciones";
    check_updates: "Check for updates", "Buscar actualizaciones";
    up_to_date: "You have the latest version.", "Tienes la última versión.";
    no_releases: "There are no published releases yet.", "Aún no hay versiones publicadas.";
    open_release: "Open release page", "Abrir página de la versión";
    licence: "MIT License", "Licencia MIT";
    not_affiliated: "Not affiliated with YouTube or Google.", "Sin relación con YouTube ni Google.";

    exported: "Exported.", "Exportado.";
    backed_up: "Backup saved.", "Copia de seguridad guardada.";
    file_too_big: "That file is larger than 20 MB, so it was not read.", "Ese archivo pesa más de 20 MB, así que no se leyó.";
}

impl Lang {
    pub fn version_line(self, version: &str) -> String {
        match self {
            Self::En => format!("Version {version}"),
            Self::Es => format!("Versión {version}"),
        }
    }

    pub fn update_available(self, version: &str) -> String {
        match self {
            Self::En => format!("Version {version} is available."),
            Self::Es => format!("La versión {version} está disponible."),
        }
    }

    pub fn adding_progress(self, done: usize, total: usize) -> String {
        match self {
            Self::En => format!("Adding {done} of {total}…"),
            Self::Es => format!("Añadiendo {done} de {total}…"),
        }
    }

    pub fn added(self, title: &str) -> String {
        match self {
            Self::En => format!("Added {title}"),
            Self::Es => format!("Se añadió {title}"),
        }
    }

    pub fn added_count(self, added: usize, total: usize) -> String {
        match self {
            Self::En => format!("Added {added} of {total}."),
            Self::Es => format!("Añadidos: {added} de {total}."),
        }
    }

    pub fn delete_category_body(self, name: &str, lists: usize) -> String {
        match (self, lists) {
            (Self::En, 1) => format!("Deletes the category “{name}” and its list."),
            (Self::En, _) => format!("Deletes the category “{name}” and its {lists} lists."),
            (Self::Es, 1) => format!("Se elimina la categoría «{name}» y su lista."),
            (Self::Es, _) => format!("Se elimina la categoría «{name}» y sus {lists} listas."),
        }
    }

    pub fn remove_tag(self, name: &str) -> String {
        match self {
            Self::En => format!("Remove the tag {name}"),
            Self::Es => format!("Quitar la etiqueta {name}"),
        }
    }

    pub fn delete_tag_body(self, name: &str) -> String {
        match self {
            Self::En => format!("Removes the tag “{name}” from every channel and video."),
            Self::Es => format!("Se quita la etiqueta «{name}» de todos los canales y videos."),
        }
    }

    pub fn delete_list_body(self, name: &str, channels: usize) -> String {
        match (self, channels) {
            (Self::En, 1) => format!("Deletes the list “{name}”, which has 1 channel."),
            (Self::En, _) => format!("Deletes the list “{name}”, which has {channels} channels."),
            (Self::Es, 1) => format!("Se elimina la lista «{name}», que tiene 1 canal."),
            (Self::Es, _) => format!("Se elimina la lista «{name}», que tiene {channels} canales."),
        }
    }

    pub fn imported(
        self,
        categories: usize,
        lists: usize,
        channels: usize,
        videos: usize,
    ) -> String {
        if categories + lists + channels + videos == 0 {
            return match self {
                Self::En => "Nothing new in that file.".into(),
                Self::Es => "No había nada nuevo en ese archivo.".into(),
            };
        }
        match self {
            Self::En => format!(
                "Imported. New categories: {categories}, lists: {lists}, channels: {channels}, marked videos: {videos}."
            ),
            Self::Es => format!(
                "Importado. Nuevas categorías: {categories}, listas: {lists}, canales: {channels}, videos marcados: {videos}."
            ),
        }
    }

    pub fn error_message(self, error: &channel_shelf_core::Error) -> String {
        use channel_shelf_core::Error;
        let es = self == Self::Es;
        let pick = |english: &str, spanish: &str| String::from(if es { spanish } else { english });
        match error {
            // The transport's own words are left out: they are not translated
            // and say nothing the user can act on.
            Error::Network(_) => pick(
                "Could not connect. Check your internet connection and try again.",
                "No se pudo conectar. Revisa tu conexión a internet e inténtalo de nuevo.",
            ),
            Error::Http(status) => {
                if es {
                    format!("El servidor respondió con el error {status}. Inténtalo más tarde.")
                } else {
                    format!("The server answered with error {status}. Try again later.")
                }
            }
            Error::NotFound => pick(
                "Not found. Check the handle or link.",
                "No se encontró. Revisa el identificador o el enlace.",
            ),
            Error::Quota => pick(
                "Your API key has used today's YouTube quota. It resets at midnight Pacific time.",
                "Tu clave de API agotó la cuota de YouTube de hoy. Se renueva a medianoche, hora del Pacífico.",
            ),
            Error::InvalidKey => pick(
                "YouTube rejected the API key. Check that it is complete and that YouTube Data API v3 is enabled.",
                "YouTube rechazó la clave de API. Revisa que esté completa y que la YouTube Data API v3 esté activada.",
            ),
            Error::Format(_) => pick(
                "The answer could not be read. YouTube or GitHub may have changed; check for a newer version.",
                "No se pudo leer la respuesta. Puede que YouTube o GitHub hayan cambiado; busca una versión más nueva.",
            ),
            Error::BadInput(_) => pick(
                "This is not a YouTube channel, handle or video.",
                "Esto no es un canal, identificador ni video de YouTube.",
            ),
            Error::EmptyName => pick("Type a name.", "Escribe un nombre."),
            Error::Duplicate => pick("That name is already in use.", "Ese nombre ya está en uso."),
            Error::NotAnExport => pick(
                "That file is not a Channel Shelf export or backup.",
                "Ese archivo no es una exportación ni una copia de Channel Shelf.",
            ),
            Error::NewerExport => pick(
                "That file was made by a newer version of Channel Shelf. Update the app first.",
                "Ese archivo lo creó una versión más nueva de Channel Shelf. Actualiza primero la aplicación.",
            ),
            Error::Database(detail) => {
                if es {
                    format!("No se pudo leer o guardar en la base de datos: {detail}")
                } else {
                    format!("The database could not be read or written: {detail}")
                }
            }
            Error::Io(detail) => {
                if es {
                    format!("No se pudo leer o guardar el archivo: {detail}")
                } else {
                    format!("The file could not be read or written: {detail}")
                }
            }
        }
    }
}
