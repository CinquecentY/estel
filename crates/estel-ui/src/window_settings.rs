//! What the writer set, as one window holds it: the Global Defaults, the
//! switches of the command line, and the steps that write a change and bring
//! every surface of the window to it.

use std::rc::Rc;
use std::time::Duration;

use estel_io::settings::{Key, Settings, SettingsMap, Toolbar, Value};
use estel_workspace::{StorySettings, StoryWriteError};
use gpui_kit::{App, Context, SharedString, Window};

use crate::MainWindow;
use crate::config_file::ConfigFile;
use crate::prose::look::{BUNDLED_PROSE_FONTS, ProseLook, font_choices};
use crate::prose::view::ProseView;
use crate::settings_state::{self, Scope, Switches};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Theme, ThemeName};

/// The settings of one window.
#[derive(Default)]
pub struct WindowSettings {
    /// The Global Defaults the writer changed, as `config.yaml` holds them
    /// (or as this run holds them, where the window keeps no file).
    global: SettingsMap,
    /// What the command line named for this run, until the writer changes
    /// that setting.
    pub(crate) switches: Switches,
    /// The fonts the Prose font list offers, read from the system once.
    fonts: Option<Rc<Vec<SharedString>>>,
    /// The Settings window, while it is open.
    pub(crate) panel: Option<crate::settings_window::SettingsPanel>,
    /// Where the Settings window was last, while this window stays open.
    pub(crate) category: crate::settings_window::Category,
    pub(crate) scope: Scope,
    /// The Formatting toolbar choice every page of the window has.
    pub(crate) toolbar: Toolbar,
    /// Typewriter centring in Zen Mode.
    pub(crate) typewriter: bool,
    /// The theme of this window's settings in effect.
    pub(crate) theme: ThemeName,
}

impl WindowSettings {
    pub(crate) fn new(global: Option<&SettingsMap>, switches: Switches) -> Self {
        Self {
            global: global.cloned().unwrap_or_default(),
            switches,
            ..Self::default()
        }
    }

    /// What a window opened from this one starts with: the same Global
    /// Defaults and the switches still in force.
    pub(crate) fn seed(&self) -> Self {
        Self::new(Some(&self.global), self.switches)
    }

    /// The Global Defaults in effect.
    pub fn global(&self) -> Settings {
        Settings::default().overlaid(&self.global)
    }

    /// The settings in effect for `story`.
    pub(crate) fn effective(&self, story: &StorySettings) -> Settings {
        settings_state::effective(
            &self.global(),
            settings_state::story_layer(story),
            &self.switches,
        )
    }

    /// The fonts the Prose font list offers.
    pub(crate) fn fonts(&mut self, cx: &App) -> Rc<Vec<SharedString>> {
        self.fonts
            .get_or_insert_with(|| Rc::new(font_choices(cx.text_system().all_font_names())))
            .clone()
    }

    /// The fonts of the list, when they were read already.
    pub(crate) fn cached_fonts(&self) -> Option<&Rc<Vec<SharedString>>> {
        self.fonts.as_ref()
    }

    /// How pages set their prose for `settings`. The system's fonts are
    /// only read when the chosen font is not a bundled one.
    pub(crate) fn look(&mut self, settings: &Settings, cx: &App) -> ProseLook {
        let chosen = settings.prose_font.trim();
        let fonts = if BUNDLED_PROSE_FONTS.contains(&chosen) {
            None
        } else {
            Some(self.fonts(cx))
        };
        settings_state::look_of(settings, |name| {
            fonts
                .as_ref()
                .is_some_and(|fonts| fonts.iter().any(|font| font.as_ref() == name))
        })
    }
}

impl MainWindow {
    /// The settings in effect in this window.
    pub fn effective_settings(&self, cx: &App) -> Settings {
        self.settings
            .effective(self.session.read(cx).story_settings())
    }

    /// The story's own settings, as the window has them.
    pub fn story_settings<'a>(&self, cx: &'a App) -> &'a StorySettings {
        self.session.read(cx).story_settings()
    }

    /// The writer sets `key` to `value` in `scope`. The change is written
    /// at once, holds for this session even when it cannot be written, and
    /// reaches every surface of the window.
    pub fn change_setting(
        &mut self,
        scope: Scope,
        key: Key,
        value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match scope {
            Scope::Global => {
                self.settings.global.insert(key, value.clone());
                if let Some(config) = self.config.as_mut() {
                    if let Err(error) = config.save_setting(key, value) {
                        eprintln!("estel: the settings could not be written: {error}");
                        self.toast(shown::COULDNT_SAVE_SETTINGS, window, cx);
                    }
                    if let Some(global) = self.config.as_ref().and_then(ConfigFile::settings) {
                        self.settings.global = global.clone();
                    }
                }
                let global = self.settings.global.clone();
                cx.defer(move |cx| {
                    crate::windows::every_window(cx, |main, window, cx| {
                        main.take_global(global.clone(), key, window, cx)
                    })
                });
            }
            Scope::Story => {
                if !self.story_settings(cx).is_writable() {
                    return;
                }
                let global = self.settings.global();
                let story = self.story_settings(cx).overrides().cloned();
                let map = settings_state::story_with(story.as_ref(), key, value, &global);
                self.write_story(map, window, cx);
            }
        }
        self.settings.switches.release(key);
        self.apply_settings(cx);
    }

    /// The Global Defaults as another window changed `key` in them: they
    /// hold here too, and the command line's choice of `key` is let go.
    fn take_global(
        &mut self,
        global: SettingsMap,
        key: Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.global = global;
        self.settings.switches.release(key);
        self.apply_settings(cx);
        self.refresh_fields(window, cx);
    }

    /// The story's own value of `key` goes: Global Defaults hold for it
    /// again.
    pub fn reset_story_setting(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut map) = self.story_settings(cx).overrides().cloned() else {
            return;
        };
        if !map.holds(key) {
            return;
        }
        map.remove(key);
        self.write_story(map, window, cx);
        self.settings.switches.release(key);
        self.apply_settings(cx);
    }

    fn write_story(&mut self, map: SettingsMap, window: &mut Window, cx: &mut Context<Self>) {
        let result = self
            .session
            .update(cx, |session, _| session.set_story_overrides(map));
        match result {
            Ok(()) | Err(StoryWriteError::Damaged | StoryWriteError::NoProject) => {}
            Err(StoryWriteError::Store(error)) => {
                eprintln!("estel: the story's settings could not be written: {error}");
                self.toast(shown::COULDNT_SAVE_STORY_SETTINGS, window, cx);
            }
        }
    }

    /// Brings every surface of the window to the settings in effect: the
    /// theme, how every page sets its prose and which formatting tools it
    /// shows (pages opened later too), and the pause before an autosave.
    pub(crate) fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.effective_settings(cx);
        self.settings.theme = settings_state::theme_name(settings.theme);
        self.show_own_theme(cx);
        let look = self.settings.look(&settings, cx);
        if look != self.look {
            self.set_look(look, cx);
        }
        if (settings.formatting_toolbar, settings.typewriter_centering)
            != (self.settings.toolbar, self.settings.typewriter)
        {
            self.settings.toolbar = settings.formatting_toolbar;
            self.settings.typewriter = settings.typewriter_centering;
            self.give_pages_settings(cx);
        }
        if let Some(autosave) = self.autosave.clone() {
            let delay = Duration::from_secs_f64(settings.autosave_delay);
            autosave.update(cx, |autosave, cx| autosave.set_delay(delay, cx));
        }
        cx.notify();
    }

    /// Makes this window's theme the one the program holds. The program
    /// holds one theme for every window, so each window sets its own before
    /// it draws; nothing outside drawing reads it.
    pub(crate) fn show_own_theme(&self, cx: &mut App) {
        let theme = self.settings.theme;
        if cx.global::<ActiveTheme>().0.name() != theme {
            cx.set_global(ActiveTheme(Theme::new(theme)));
        }
    }

    /// Gives every page of the window its formatting tools and what Zen
    /// Mode asks of it.
    pub(crate) fn give_pages_settings(&self, cx: &mut App) {
        let pages: Vec<_> = self.panes.views().map(|(_, page)| page.clone()).collect();
        for page in pages.into_iter().chain([self.prose.clone()]) {
            self.give_toolbar(&page, cx);
        }
    }

    /// Gives `page` the window's Formatting toolbar choice, which is the
    /// Bubble choice in Zen Mode, and whether Zen Mode and its typewriter
    /// centring are on.
    pub(crate) fn give_toolbar(&self, page: &gpui_kit::Entity<ProseView>, cx: &mut App) {
        let mode = if self.zen_on() {
            Toolbar::Bubble
        } else {
            self.settings.toolbar
        };
        let (zen, centre, tooltips) = (self.zen_on(), self.centring(), self.tooltips.clone());
        page.update(cx, |page, cx| {
            page.set_toolbar(mode, tooltips);
            page.set_zen(zen, centre);
            cx.notify();
        });
    }

    /// A project was opened in the window: its settings come into effect,
    /// and a settings file that cannot be read is told about once.
    pub(crate) fn settings_opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_settings(cx);
        if matches!(self.story_settings(cx), StorySettings::Damaged(_)) {
            self.toast(shown::STORY_SETTINGS_UNREADABLE, window, cx);
        }
    }

    /// Shows `text` as a plain toast.
    pub(crate) fn toast(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let content = crate::kit::toast::ToastContent {
            text: SharedString::from(text.to_owned()),
            links: Vec::new(),
            offers_undo: false,
        };
        self.overlays
            .toast
            .update(cx, |toast, cx| toast.show(content, window, cx));
    }
}
