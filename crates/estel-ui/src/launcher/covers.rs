//! The covers of the recent list, decoded away from the main thread, and
//! what an entry's menu does: open, set or remove its cover, show its
//! folder, take it off the list.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use estel_io::{cover, recent};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Global, PathPromptOptions, RenderImage, Task, WeakEntity, Window};

use super::recents::{TILE_HEIGHT, TILE_WIDTH};
use crate::MainWindow;
use crate::kit::menu::{Area, MenuEntry, MenuItem, MenuSpec, after_close};
use crate::project_switch::Asker;
use crate::shown_text as shown;

/// The width of an entry's menu.
pub const MENU_WIDTH: f32 = 220.0;

/// The covers decoded for the scale they were drawn at; `None` for a
/// project without one, or with one that does not decode.
#[derive(Default)]
pub struct Covers {
    scale: f32,
    images: HashMap<PathBuf, Option<Arc<RenderImage>>>,
    /// The folders whose covers the batch being decoded reads, while they
    /// are still wanted as it read them.
    asked: HashSet<PathBuf>,
    loading: Option<Task<()>>,
}

impl Covers {
    /// The decoded cover of the project in `folder`, if it has one yet.
    pub fn image(&self, folder: &Path) -> Option<Arc<RenderImage>> {
        self.images.get(folder).cloned().flatten()
    }

    /// Reads the cover of `folder` again when next drawn; what a batch
    /// still decoding read for it is dropped.
    pub fn forget(&mut self, folder: &Path) {
        self.images.remove(folder);
        self.asked.remove(folder);
    }

    /// A batch starts decoding the covers of `folders`.
    fn ask(&mut self, folders: &[PathBuf]) {
        self.asked = folders.iter().cloned().collect();
    }

    /// The batch decoded at `scale` ends: only what is still wanted, at the
    /// scale drawn now, is kept.
    fn take(&mut self, scale: f32, decoded: Vec<(PathBuf, Option<Arc<RenderImage>>)>) {
        let asked = std::mem::take(&mut self.asked);
        if self.scale == scale {
            self.images.extend(
                decoded
                    .into_iter()
                    .filter(|(folder, _)| asked.contains(folder)),
            );
        }
    }

    /// Whether the covers of every entry are decoded or being decoded.
    pub fn settled(&self) -> bool {
        self.loading.is_none()
    }
}

/// What moves a cover into the system's trash, what shows a folder in the
/// system's file manager and what opens a folder or a file with the
/// system's program for it. The program sets the system's own at start; a
/// test puts its own in their place.
#[derive(Clone, Copy)]
pub struct Hands {
    pub bin: fn(&Path) -> Result<(), String>,
    pub reveal: fn(&Path) -> std::io::Result<()>,
    pub open: fn(&Path) -> std::io::Result<()>,
}

impl Global for Hands {}

impl Hands {
    /// The system's trash, file manager and opener.
    pub fn system() -> Self {
        Self {
            bin: cover::to_trash,
            reveal: estel_io::reveal::reveal,
            open: estel_io::reveal::open,
        }
    }
}

/// Hands that touch nothing outside the program and say so.
const NO_HANDS: Hands = Hands {
    bin: |_| Err("nothing outside the program is touched".to_owned()),
    reveal: |_| {
        Err(std::io::Error::other(
            "nothing outside the program is touched",
        ))
    },
    open: |_| {
        Err(std::io::Error::other(
            "nothing outside the program is touched",
        ))
    },
};

/// The hands the program was given; without any, nothing outside the
/// program is touched.
pub(crate) fn hands(cx: &App) -> Hands {
    cx.try_global::<Hands>().copied().unwrap_or(NO_HANDS)
}

/// The size, in device pixels, a tile's cover is decoded at.
pub fn decoded_size(scale: f32) -> (u32, u32) {
    (
        (TILE_WIDTH * scale).round() as u32,
        (TILE_HEIGHT * scale).round() as u32,
    )
}

impl MainWindow {
    /// Starts decoding the covers not yet read, when the list shows tiles.
    pub(super) fn want_covers(&mut self, window: &Window, cx: &mut Context<Self>) {
        let covers = &mut self.recents.covers;
        if !self.recents.tiles || covers.loading.is_some() {
            return;
        }
        let scale = window.scale_factor();
        if covers.scale != scale {
            covers.scale = scale;
            covers.images.clear();
        }
        let missing: Vec<PathBuf> = self
            .recents
            .list
            .iter()
            .map(|entry| entry.path.clone())
            .filter(|path| !covers.images.contains_key(path))
            .collect();
        if missing.is_empty() {
            return;
        }
        covers.ask(&missing);
        let (width, height) = decoded_size(scale);
        let decoding = cx.background_spawn(async move {
            missing
                .into_iter()
                .map(|folder| {
                    let image = cover::thumbnail(&folder, width, height)
                        .map(|frame| Arc::new(RenderImage::new([frame])));
                    (folder, image)
                })
                .collect::<Vec<_>>()
        });
        covers.loading = Some(cx.spawn(async move |this, cx| {
            let decoded = decoding.await;
            let _ = this.update(cx, |main, cx| {
                let covers = &mut main.recents.covers;
                covers.loading = None;
                covers.take(scale, decoded);
                cx.notify();
            });
        }));
    }

    /// Opens entry `at`: its project, or the card when its folder is gone.
    pub(super) fn open_recent(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.recents.list.get(at).map(|entry| entry.path.clone()) else {
            return;
        };
        self.recents.current = Some(at);
        if !folder.is_dir() {
            self.recents.card = Some(folder);
            window.focus(&self.launcher.list, cx);
            cx.notify();
            return;
        }
        self.open_folder_here(folder, Asker::Window, window, cx);
    }

    /// Takes entry `at` off the list and nothing else: the project's folder
    /// and files stay as they are. The focus goes to the entry after, else
    /// the one before, else New Project.
    pub(crate) fn remove_recent(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.recents.list.get(at).map(|entry| entry.path.clone()) else {
            return;
        };
        self.forget_entry(&folder, cx);
        let count = self.recents.list.len();
        if count == 0 {
            self.recents.current = None;
            window.focus(&self.launcher.new_project, cx);
        } else {
            self.recents.current = Some(at.min(count - 1));
            window.focus(&self.launcher.list, cx);
        }
        cx.notify();
    }

    /// Drops the entry of `folder` from the list as the file holds it now
    /// and writes the list. A list that cannot be read is left as it is.
    fn forget_entry(&mut self, folder: &Path, cx: &mut App) {
        let list = std::mem::take(&mut self.recents.list);
        self.recents.list = recent::removed(list, folder);
        self.recents.covers.forget(folder);
        if self.recents.card.as_deref() == Some(folder) {
            self.recents.card = None;
        }
        self.recents.hovered = None;
        let Some(file) = &self.recents.file else {
            return;
        };
        match recent::change(file, |list| Some(recent::removed(list, folder))) {
            Ok(recent::Changed::Written(list)) => {
                self.recents.list = list.clone();
                super::spread_list(list, cx);
            }
            Ok(_) => eprintln!(
                "estel: {} cannot be read and is left as it is",
                file.display()
            ),
            Err(error) => eprintln!("estel: {error}"),
        }
    }

    /// The card's buttons: Locate Folder… or Remove from Recent.
    pub(super) fn press_card(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.card_index() else {
            return;
        };
        if index == 0 {
            self.locate_folder(at, window, cx);
        } else {
            self.remove_recent(at, window, cx);
        }
    }

    /// The menu of entry `at`, at `anchor`.
    pub(super) fn open_entry_menu(
        &mut self,
        at: usize,
        anchor: Area,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.recents.list.get(at).map(|entry| entry.path.clone()) else {
            return;
        };
        let this = cx.entity().downgrade();
        let item =
            |icon: &'static str,
             label: &'static str,
             act: fn(&mut MainWindow, &Path, &mut Window, &mut Context<MainWindow>)| {
                let folder = folder.clone();
                MenuEntry::Item(MenuItem {
                    icon: Some(icon),
                    label: label.into(),
                    shortcut: None,
                    hint: None,
                    action: after_close(this.clone(), move |main, window, cx| {
                        act(main, &folder, window, cx)
                    }),
                    muted: false,
                })
            };
        let mut entries = vec![
            item("book-open-text", shown::OPEN, |main, folder, window, cx| {
                if let Some(at) = main.index_of(folder) {
                    main.open_recent(at, window, cx);
                }
            }),
            item("image", shown::SET_COVER, |main, folder, window, cx| {
                main.set_cover(folder.to_path_buf(), window, cx);
            }),
        ];
        if cover::exists(&folder) {
            entries.push(item(
                "trash",
                shown::REMOVE_COVER,
                |main, folder, window, cx| {
                    main.remove_cover(folder, window, cx);
                },
            ));
        }
        entries.push(item(
            "folder-open",
            shown::SHOW_IN_FOLDER,
            |main, folder, window, cx| main.show_in_folder(folder, window, cx),
        ));
        entries.push(MenuEntry::Separator);
        entries.push(item(
            "x",
            shown::REMOVE_FROM_RECENT,
            |main, folder, window, cx| {
                if let Some(at) = main.index_of(folder) {
                    main.remove_recent(at, window, cx);
                }
            },
        ));
        let menu = MenuSpec {
            name: shown::RECENT_PROJECT_MENU.into(),
            entries,
            width: MENU_WIDTH,
            icon: crate::kit::menu::ICON,
        };
        self.open_menu(menu, anchor, by_key, window, cx);
        // Set once the menu is open: opening a menu lets go of the last.
        self.recents.menu_for = Some(folder);
    }

    /// Where the entry of `folder` stands in the list now.
    fn index_of(&self, folder: &Path) -> Option<usize> {
        self.recents
            .list
            .iter()
            .position(|entry| entry.path == folder)
    }

    /// Asks for a picture and makes it the cover of `folder`'s project, in
    /// the background; a picture that cannot be used leaves the old cover.
    fn set_cover(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.choosing {
            return;
        }
        self.overlays.choosing = true;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(shown::SET_COVER.into()),
        });
        let handle = window.window_handle();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let answer = chosen.await;
            let _ = this.update(cx, |main, _| main.overlays.choosing = false);
            let Some(picture) = answer
                .ok()
                .and_then(Result::ok)
                .flatten()
                .and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            let project = folder.clone();
            let result = cx
                .background_spawn(async move { cover::set(&project, &picture) })
                .await;
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |main, cx| {
                    match result {
                        Ok(()) => main.recents.covers.forget(&folder),
                        Err(error) => main.toast(cover_failure(&error), window, cx),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Moves the cover of `folder`'s project to the system's trash.
    fn remove_cover(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let bin = hands(cx).bin;
        match cover::remove_with(folder, bin) {
            Ok(()) => self.recents.covers.forget(folder),
            Err(_) => self.toast(shown::TRASH_FAILED, window, cx),
        }
        cx.notify();
    }

    /// Shows `folder` in the system's file manager; a gone folder opens
    /// its card.
    fn show_in_folder(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if !folder.is_dir() {
            self.recents.card = Some(folder.to_path_buf());
            window.focus(&self.launcher.list, cx);
            cx.notify();
            return;
        }
        if (hands(cx).reveal)(folder).is_err() {
            self.toast(shown::FOLDER_DID_NOT_OPEN, window, cx);
        }
    }

    /// Asks where the project of entry `at` went; a chosen folder opens
    /// here, and once it is open the old entry goes.
    fn locate_folder(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(gone) = self.recents.list.get(at).map(|entry| entry.path.clone()) else {
            return;
        };
        if self.overlays.choosing {
            return;
        }
        self.overlays.choosing = true;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(shown::LOCATE_FOLDER.into()),
        });
        let handle = window.window_handle();
        cx.spawn(async move |this: WeakEntity<Self>, cx| {
            let answer = chosen.await;
            let _ = this.update(cx, |main, _| main.overlays.choosing = false);
            let Some(folder) = answer
                .ok()
                .and_then(Result::ok)
                .flatten()
                .and_then(|paths| paths.into_iter().next())
            else {
                return;
            };
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |main, cx| {
                    main.open_folder_here(folder, Asker::Window, window, cx);
                    let opened = main.session.read(cx).folder().map(Path::to_path_buf);
                    if opened.is_some_and(|open| open != gone) {
                        main.forget_entry(&gone, cx);
                    }
                });
            });
        })
        .detach();
    }
}

/// What the toast says when a picture did not become the cover.
fn cover_failure(error: &cover::CoverError) -> &'static str {
    match error {
        cover::CoverError::NotAPicture(_) => shown::COVER_NOT_A_PICTURE,
        _ => shown::COVER_NOT_WRITTEN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_forgotten_while_its_batch_decodes_is_read_again() {
        let (kept, forgotten, removed) = (
            PathBuf::from("D:/kept"),
            PathBuf::from("D:/set-meanwhile"),
            PathBuf::from("D:/off-the-list"),
        );
        let mut covers = Covers {
            scale: 1.0,
            ..Covers::default()
        };
        covers.ask(&[kept.clone(), forgotten.clone(), removed.clone()]);
        covers.forget(&forgotten);
        covers.forget(&removed);
        covers.take(
            1.0,
            vec![
                (kept.clone(), None),
                (forgotten.clone(), None),
                (removed.clone(), None),
            ],
        );
        assert!(covers.images.contains_key(&kept));
        assert!(!covers.images.contains_key(&forgotten), "asked for again");
        assert!(!covers.images.contains_key(&removed));
        // A batch decoded at another scale keeps nothing.
        covers.ask(std::slice::from_ref(&forgotten));
        covers.scale = 1.25;
        covers.take(1.0, vec![(forgotten.clone(), None)]);
        assert!(!covers.images.contains_key(&forgotten));
    }
}
