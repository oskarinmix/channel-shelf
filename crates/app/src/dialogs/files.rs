//! Export, import, backup and restore through the system's file dialogs.

use super::*;
use channel_shelf_core::{Error, share};
use gpui_kit::component::notification::Notification;
use std::{
    io::Read as _,
    path::{Path, PathBuf},
};

const LARGEST: u64 = 20 * 1024 * 1024;

pub(super) enum ReadError {
    TooBig,
    Core(Error),
}

impl ReadError {
    pub(super) fn message(&self, lang: Lang) -> String {
        match self {
            Self::TooBig => lang.file_too_big().to_owned(),
            Self::Core(error) => lang.error_message(error),
        }
    }
}

impl From<Error> for ReadError {
    fn from(error: Error) -> Self {
        Self::Core(error)
    }
}

/// The text of a file the user picked, refused when over 20 MB.
pub(super) fn read_limited(path: &Path) -> Result<String, ReadError> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(LARGEST + 1).read_to_end(&mut bytes))
        .map_err(Error::Io)?;
    if bytes.len() as u64 > LARGEST {
        return Err(ReadError::TooBig);
    }
    Ok(String::from_utf8(bytes).map_err(|_| Error::NotAnExport)?)
}

/// A file name every system accepts, ending in `.json`.
fn file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .take(80)
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']);
    // Windows keeps these names for devices, whatever their extension.
    let stem = cleaned.split('.').next().unwrap_or_default().trim_end();
    let numbered = |prefix: &str| {
        stem.len() == 4
            && stem.is_char_boundary(3)
            && stem[..3].eq_ignore_ascii_case(prefix)
            && stem.as_bytes()[3].is_ascii_digit()
    };
    let reserved = ["con", "prn", "aux", "nul"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
        || numbered("com")
        || numbered("lpt");
    if cleaned.is_empty() || reserved {
        "channel-shelf.json".into()
    } else {
        format!("{cleaned}.json")
    }
}

fn start_folder() -> PathBuf {
    directories::UserDirs::new()
        .map(|folders| {
            folders
                .document_dir()
                .unwrap_or_else(|| folders.home_dir())
                .to_owned()
        })
        .unwrap_or_else(|| PathBuf::from("."))
}

enum Saved {
    Export(share::ExportScope),
    Backup,
}

fn save(state: &State, what: Saved, name: String, window: &mut Window, cx: &mut App) {
    let chosen = cx.prompt_for_new_path(&start_folder(), Some(&name));
    let state = state.clone();
    window
        .spawn(cx, async move |cx| {
            // `Ok(None)` is the user cancelling.
            let mut path = match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => return report(cx, error.to_string()),
            };
            if path.extension().is_none() && !path.with_extension("json").exists() {
                path.set_extension("json");
            }
            let backup = matches!(what, Saved::Backup);
            let Ok(work) = cx.update(|_, cx| {
                state.read(cx).background(move |store, _| {
                    let json = match what {
                        Saved::Export(scope) => share::export(store, &scope)?,
                        Saved::Backup => share::backup(store)?,
                    };
                    std::fs::write(path, json)?;
                    Ok::<_, Error>(())
                })
            }) else {
                return;
            };
            let result = work.await;
            cx.update(|window, cx| {
                let lang = Lang::get(cx);
                let note = match result {
                    Ok(()) if backup => Notification::success(lang.backed_up()),
                    Ok(()) => Notification::success(lang.exported()),
                    Err(error) => Notification::error(lang.error_message(&error)),
                };
                window.push_notification(note, cx);
            })
            .ok();
        })
        .detach();
}

/// Shows a failure of the system's own file dialog.
fn report(cx: &mut AsyncWindowContext, message: String) {
    cx.update(|window, cx| window.push_notification(Notification::error(message), cx))
        .ok();
}

pub(super) fn export(
    state: &State,
    scope: share::ExportScope,
    name: &str,
    window: &mut Window,
    cx: &mut App,
) {
    save(state, Saved::Export(scope), file_name(name), window, cx);
}

pub(super) fn backup(state: &State, window: &mut Window, cx: &mut App) {
    let today = jiff::Zoned::now().date();
    let name = file_name(&format!("channel-shelf-backup-{today}"));
    save(state, Saved::Backup, name, window, cx);
}

/// `Ok(None)` is the user cancelling; an error is the system dialog's own.
pub(super) fn pick_file(cx: &App) -> impl Future<Output = Result<Option<PathBuf>, String>> + use<> {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    async move {
        match chosen.await {
            Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Ok(None),
        }
    }
}

pub(super) fn import(state: &State, window: &mut Window, cx: &mut App) {
    let chosen = pick_file(cx);
    let state = state.clone();
    window
        .spawn(cx, async move |cx| {
            let path = match chosen.await {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(message) => return report(cx, message),
            };
            let Ok(work) = cx.update(|_, cx| {
                state.read(cx).background(move |store, _| {
                    let json = read_limited(&path)?;
                    Ok::<_, ReadError>(share::import(store, &json)?)
                })
            }) else {
                return;
            };
            let result = work.await;
            cx.update(|window, cx| {
                let lang = Lang::get(cx);
                let note = match result {
                    Ok(added) => {
                        state.update(cx, |state, cx| {
                            state.reload(cx);
                            state.refresh(false, cx);
                        });
                        Notification::success(lang.imported(
                            added.categories,
                            added.lists,
                            added.channels,
                            added.videos,
                        ))
                    }
                    Err(error) => Notification::error(error.message(lang)),
                };
                window.push_notification(note, cx);
            })
            .ok();
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::{LARGEST, ReadError, file_name, read_limited};

    #[test]
    fn suggested_names_are_safe() {
        assert_eq!(file_name("Rust"), "Rust.json");
        assert_eq!(file_name("C/C++: tips?"), "C-C++- tips-.json");
        assert_eq!(file_name("../.."), "-.json");
        assert_eq!(file_name("  ..  "), "channel-shelf.json");
        assert_eq!(file_name("con"), "channel-shelf.json");
        assert_eq!(file_name("COM1.old"), "channel-shelf.json");
        assert_eq!(file_name("Programación"), "Programación.json");
        assert_eq!(file_name("añoñ"), "añoñ.json");
        assert_eq!(file_name(&"a".repeat(300)).len(), 85);
    }

    #[test]
    fn large_files_are_refused() {
        let path = std::env::temp_dir().join(format!("shelf-{}.json", std::process::id()));
        std::fs::write(&path, "{}").unwrap();
        assert!(matches!(read_limited(&path), Ok(text) if text == "{}"));
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(LARGEST + 1)
            .unwrap();
        assert!(matches!(read_limited(&path), Err(ReadError::TooBig)));
        std::fs::remove_file(&path).unwrap();
    }
}
