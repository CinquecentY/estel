//! The title bar's two menus and what only their rows do: show the
//! project's folder, close the project to the Launcher, quit, and open the
//! log folder and the licence texts outside the program.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use estel_workspace::DocId;
use gpui_kit::{
    AnyWindowHandle, App, Context, FocusHandle, InteractiveElement, WeakEntity, Window,
};

use crate::floating_keys::Over;
use crate::keymap::Shortcut;
use crate::kit::menu::{Area, MenuAction, MenuEntry, MenuItem, MenuSpec, MenuView, after_close};
use crate::launcher::covers::hands;
use crate::save_guard::AfterSave;
use crate::shown_text as shown;
use crate::title_bar::{TitleMenu, TitleMenus};
use crate::{MainWindow, NewProject, OpenProjectFolder, OpenSettings};

/// The widths of the Estel menu and of the story's menu.
pub const ESTEL_MENU_WIDTH: f32 = 272.0;
pub const STORY_MENU_WIDTH: f32 = 256.0;

/// The file Open Full Licence Texts writes, beside the settings.
pub const LICENCE_FILE: &str = "Estel licences.txt";

/// What the window keeps of the bar's menus and of the About window.
pub struct TitleState {
    /// The bar's menu that is open, and the menu it is.
    pub(crate) open: Option<(TitleMenu, WeakEntity<MenuView>)>,
    /// The focus stops of the two buttons, the Estel button's first.
    pub(crate) focus: [FocusHandle; 2],
    /// The About window, while it is open.
    pub about: Option<crate::about::About>,
}

impl TitleState {
    pub fn new(cx: &mut gpui_kit::App) -> Self {
        Self {
            open: None,
            focus: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
            about: None,
        }
    }
}

/// A row of a title menu that sends `action` through the window's own
/// handler for it, as its key does.
fn sends(action: fn() -> Box<dyn gpui_kit::Action>) -> MenuAction {
    Rc::new(move |window, cx| window.dispatch_action(action(), cx))
}

fn row(
    icon: &'static str,
    label: &'static str,
    shortcut: Option<Shortcut>,
    action: MenuAction,
) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        icon: Some(icon),
        label: label.into(),
        shortcut,
        hint: None,
        action,
        muted: false,
    })
}

/// How many projects the story's menu lists.
pub const MENU_RECENTS: usize = 5;

impl MainWindow {
    /// The story's menu's list of the projects opened lately: a hairline,
    /// the heading, then up to `MENU_RECENTS` other projects, newest first,
    /// each with how long ago it was open. Nothing without another project.
    fn recent_rows(&self, this: WeakEntity<Self>, cx: &App) -> Vec<MenuEntry> {
        let own = self.session.read(cx).folder();
        let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => a == b,
        };
        let now = estel_io::recent::now();
        let rows: Vec<MenuEntry> = (self.recents.list.iter())
            .filter(|entry| !own.is_some_and(|own| same(own, &entry.path)))
            .take(MENU_RECENTS)
            .map(|entry| {
                let folder = entry.path.clone();
                MenuEntry::Item(MenuItem {
                    icon: Some("book-open-text"),
                    label: entry.title.clone().into(),
                    shortcut: None,
                    hint: crate::launcher::entry::age_of(&entry.time, &now).map(Into::into),
                    action: after_close(this.clone(), move |main, window, cx| {
                        main.open_folder_here(folder.clone(), window, cx)
                    }),
                    muted: false,
                })
            })
            .collect();
        if rows.is_empty() {
            return rows;
        }
        let heading = MenuEntry::Heading(shown::RECENT_PROJECTS.into());
        [MenuEntry::Separator, heading]
            .into_iter()
            .chain(rows)
            .collect()
    }
}

/// Opens the log folder `folder`, made first when it is missing.
pub(crate) fn open_log_folder_in(
    folder: Option<&Path>,
    open: fn(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let folder = folder.ok_or_else(|| std::io::Error::other("the program keeps no log"))?;
    std::fs::create_dir_all(folder)?;
    open(folder)
}

/// Writes `text` into the licence file in `folder`, unless the file holds
/// it already, and gives the file's path.
pub(crate) fn write_licence_texts(folder: Option<&Path>, text: &str) -> std::io::Result<PathBuf> {
    let folder = folder.ok_or_else(|| std::io::Error::other("the program keeps no settings"))?;
    let file = folder.join(LICENCE_FILE);
    if std::fs::read(&file).ok().as_deref() != Some(text.as_bytes()) {
        estel_io::fs::write_atomic(&file, text.as_bytes()).map_err(std::io::Error::other)?;
    }
    Ok(file)
}

impl MainWindow {
    /// Gives the title bar its two menu buttons.
    pub(crate) fn hook_title_menus(&mut self, cx: &mut Context<Self>) {
        let (this, open, ring) = (
            cx.entity().downgrade(),
            cx.entity().downgrade(),
            cx.entity().downgrade(),
        );
        let menus = TitleMenus {
            press: Rc::new(move |menu, by_key, window, cx| {
                let _ = this.update(cx, |main, cx| {
                    main.open_title_menu(menu, by_key, window, cx)
                });
            }),
            open: Rc::new(move |cx| {
                open.upgrade()
                    .and_then(|main| main.read(cx).title_menu_open())
            }),
            ring: Rc::new(move |cx| {
                ring.upgrade()
                    .is_some_and(|main| main.read(cx).keyboard_ring)
            }),
            focus: self.overlays.title.focus.clone(),
        };
        self.title_bar
            .update(cx, |bar, _| bar.set_title_menus(menus));
    }

    /// The bar's menu that is open now.
    pub fn title_menu_open(&self) -> Option<TitleMenu> {
        let (menu, view) = self.overlays.title.open.as_ref()?;
        let open = self.overlays.menu.as_ref()?;
        (open.view.downgrade() == *view).then_some(*menu)
    }

    /// Opens `menu` under its button, in place of any other menu; never
    /// over a floating window, the New Project dialog or the picker.
    pub(crate) fn open_title_menu(
        &mut self,
        menu: TitleMenu,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.over(), Over::Nothing | Over::Menu)
            || self.new_project.is_some()
            || self.picker.is_some()
        {
            return;
        }
        let has_project = self.session.read(cx).folder().is_some();
        if menu == TitleMenu::Story && !has_project {
            return;
        }
        let Some(drawn) = self.title_bar.read(cx).drawn(menu) else {
            return;
        };
        let this = cx.entity().downgrade();
        let (name, width, entries) = match menu {
            TitleMenu::Estel => (
                shown::ESTEL,
                ESTEL_MENU_WIDTH,
                vec![
                    row(
                        "plus",
                        shown::NEW_PROJECT_MORE,
                        Some(Shortcut::NewProject),
                        sends(|| Box::new(NewProject)),
                    ),
                    row(
                        "folder-simple",
                        shown::OPEN_PROJECT_MORE,
                        Some(Shortcut::OpenProjectFolder),
                        sends(|| Box::new(OpenProjectFolder)),
                    ),
                    row(
                        "gear-six",
                        shown::SETTINGS_MORE,
                        Some(Shortcut::OpenSettings),
                        sends(|| Box::new(OpenSettings)),
                    ),
                    MenuEntry::Separator,
                    row(
                        "info",
                        shown::ABOUT_ESTEL,
                        None,
                        after_close(this.clone(), Self::open_about),
                    ),
                    row(
                        "sign-out",
                        shown::QUIT_ESTEL,
                        Some(Shortcut::Quit),
                        after_close(this, Self::quit_estel),
                    ),
                ],
            ),
            TitleMenu::Story => (
                shown::PROJECT_SETTINGS_MORE,
                STORY_MENU_WIDTH,
                vec![
                    row(
                        "gear-six",
                        shown::PROJECT_SETTINGS_MORE,
                        None,
                        after_close(this.clone(), Self::open_project_settings),
                    ),
                    row(
                        "folder-open",
                        shown::SHOW_PROJECT_FOLDER,
                        None,
                        after_close(this.clone(), Self::show_project_folder),
                    ),
                    row(
                        "x",
                        shown::CLOSE_PROJECT,
                        None,
                        after_close(this.clone(), Self::close_to_launcher),
                    ),
                ]
                .into_iter()
                .chain(self.recent_rows(this, cx))
                .collect(),
            ),
        };
        let spec = MenuSpec {
            name: name.into(),
            entries,
            width,
            icon: crate::kit::menu::ICON,
        };
        // The menu hangs from the bar's lower edge, from the button's fill.
        let (x, y) = (f32::from(drawn.left()), f32::from(drawn.top()));
        let anchor = Area {
            x,
            y,
            width: f32::from(drawn.size.width),
            height: crate::title_bar::HEIGHT - y,
        };
        self.open_menu(spec, anchor, by_key, window, cx);
        self.overlays.title.open = self
            .overlays
            .menu
            .as_ref()
            .map(|open| (menu, open.view.downgrade()));
        cx.notify();
    }

    /// One of the bar's menus closed: a press of the pointer on the other
    /// button, which the menu's cover took, opens the other menu.
    pub(crate) fn title_menu_closed(
        &mut self,
        menu: &gpui_kit::Entity<MenuView>,
        chosen: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((closed, _)) = self
            .overlays
            .title
            .open
            .take_if(|(_, view)| *view == menu.downgrade())
        else {
            return;
        };
        if chosen.is_some() || window.last_input_was_keyboard() {
            return;
        }
        let other = match closed {
            TitleMenu::Estel => TitleMenu::Story,
            TitleMenu::Story => TitleMenu::Estel,
        };
        let pressed_other = self
            .title_bar
            .read(cx)
            .drawn(other)
            .is_some_and(|drawn| drawn.contains(&window.mouse_position()));
        if pressed_other {
            self.open_title_menu(other, false, window, cx);
        }
    }

    /// `Project Settings…`: the Settings window on this story's settings.
    pub(crate) fn open_project_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.scope = crate::settings_state::Scope::Story;
        self.open_settings(window, cx);
    }

    /// `Show Project Folder`: the project's folder in the system's file
    /// manager.
    pub(crate) fn show_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.session.read(cx).folder().map(Path::to_path_buf) else {
            return;
        };
        if let Err(error) = (hands(cx).open)(&folder) {
            eprintln!("estel: {}: {error}", folder.display());
            self.toast(shown::FOLDER_DID_NOT_OPEN, window, cx);
        }
    }

    /// `Open Log Folder`: the program's log folder, made when missing.
    pub(crate) fn open_log_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = open_log_folder_in(estel_io::log::folder(), hands(cx).open) {
            eprintln!("estel: the log folder: {error}");
            self.toast(shown::COULDNT_OPEN_LOG_FOLDER, window, cx);
        }
    }

    /// `Open Full Licence Texts`: the built-in texts, written beside the
    /// settings when the file there differs, then opened.
    pub(crate) fn open_licence_texts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.config.as_ref().and_then(|config| config.folder());
        let opened = write_licence_texts(folder, estel_assets::LICENCES)
            .and_then(|file| (hands(cx).open)(&file));
        if let Err(error) = opened {
            eprintln!("estel: the licence texts: {error}");
            self.toast(shown::COULDNT_OPEN_LICENCE_TEXTS, window, cx);
        }
    }

    /// `Close Project`: saved as the window's close saves, then the window
    /// shows the Launcher.
    pub(crate) fn close_to_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.read(cx).folder().is_none() {
            return;
        }
        self.close_what_floats(window, cx);
        if self.save_or_ask(AfterSave::Launcher, window, cx) {
            self.closed_to_launcher(window, cx);
        }
    }

    /// Lets go of the saved project and shows the Launcher in its place.
    pub(crate) fn closed_to_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_project(cx);
        self.install(estel_workspace::WorkspaceSession::empty(), window, cx);
        self.opened(cx);
    }

    /// `Quit Estel`, from any window by any way: every window quits.
    pub(crate) fn quit_estel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Deferred past every window's update, so that each can be reached.
        let _ = window;
        cx.defer(quit_all);
    }

    /// The quit's save in this window: whether it must wait here. A prompt
    /// showing already waits for the quit. Otherwise every changed scene is
    /// saved, and the window must ask about a scene that cannot be, unless
    /// Close Anyway let go of it at its version.
    fn quit_saves_here(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(prompt) = self.save_prompt.as_mut() {
            prompt.then = AfterSave::Quit;
            return true;
        }
        self.close_what_floats(window, cx);
        if self.session.read(cx).folder().is_none() {
            return false;
        }
        self.settle_naming_on_close(cx);
        self.commit_chronology(cx);
        if self.save_changes(cx) {
            return false;
        }
        let unsaved = self.unsaved_versions(cx);
        let let_go =
            |mark: &HashMap<DocId, u64>| unsaved.iter().all(|(d, v)| mark.get(d) == Some(v));
        !self.quit_anyway.as_ref().is_some_and(let_go)
    }

    /// The window's handler of the Quit key.
    pub(crate) fn with_quit_key(
        &self,
        root: gpui_kit::Div,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        root.on_action(cx.listener(|this, _: &crate::actions::Quit, window, cx| {
            if this.key_acts(crate::floating_keys::WindowKey::Other) {
                this.quit_estel(window, cx);
            }
        }))
    }
}

/// Quits: every window saves first; then the first window from the front
/// that must ask shows its prompt, comes forward, and the quit waits for its
/// answer. When none must, every window closes its project and goes; the
/// program ends with the last window, never before.
pub(crate) fn quit_all(cx: &mut App) {
    let mut windows = crate::main_windows(cx);
    let order = cx
        .window_stack()
        .unwrap_or_else(|| cx.active_window().into_iter().collect());
    // A window the system does not name in its order goes last.
    let place = |handle: &AnyWindowHandle| order.iter().position(|o| o == handle);
    windows.sort_by_key(|(handle, _)| place(handle).unwrap_or(usize::MAX));
    let waits: Vec<bool> = windows
        .iter()
        .map(|(handle, main)| {
            handle
                .update(cx, |_, window, cx| {
                    main.update(cx, |main, cx| main.quit_saves_here(window, cx))
                })
                .unwrap_or(false)
        })
        .collect();
    if let Some(at) = waits.iter().position(|waits| *waits) {
        let (handle, main) = &windows[at];
        let _ = handle.update(cx, |_, window, cx| {
            main.update(cx, |main, cx| {
                if main.save_prompt.is_none() {
                    main.ask_about_unsaved(AfterSave::Quit, window, cx);
                }
            });
            window.activate_window();
        });
        return;
    }
    for (handle, main) in windows {
        let _ = handle.update(cx, |_, window, cx| {
            main.update(cx, |main, cx| main.close_project(cx));
            window.remove_window();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opens(_: &Path) -> std::io::Result<()> {
        Ok(())
    }

    #[test]
    fn the_log_folder_is_made_when_missing_and_refused_when_there_is_none_or_it_cannot_be() {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("logs");
        assert!(open_log_folder_in(Some(&missing), opens).is_ok());
        assert!(missing.is_dir());
        assert!(open_log_folder_in(Some(&missing), opens).is_ok());
        assert!(open_log_folder_in(None, opens).is_err());
        let file = root.path().join("a file");
        std::fs::write(&file, "x").unwrap();
        assert!(open_log_folder_in(Some(&file.join("logs")), opens).is_err());
    }

    #[test]
    fn the_licence_file_is_written_only_when_it_differs() {
        let root = tempfile::tempdir().unwrap();
        let file = write_licence_texts(Some(root.path()), "text\n").unwrap();
        assert_eq!(file, root.path().join(LICENCE_FILE));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "text\n");
        std::fs::write(&file, "older\n").unwrap();
        write_licence_texts(Some(root.path()), "text\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "text\n");
        assert!(write_licence_texts(None, "text\n").is_err());
    }
}
