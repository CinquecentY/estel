//! The Settings window: a floating window over the main window with two
//! scopes, Global Defaults and the open story, and two categories. Every
//! change applies at once; there is no Apply button. This module opens and
//! closes it, keeps its focus and commits its fields; `form` draws it.

pub mod form;

use std::time::{Duration, Instant};

use estel_io::settings::{Key, ParagraphKey, Settings, SettingsMap, ThemeKey, Toolbar, Value};
use estel_workspace::StorySettings;
use estel_workspace::overlay::Floating;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, ScrollHandle, Subscription,
    WeakEntity, Window,
};

use crate::MainWindow;
use crate::settings_state::{self, Scope};

/// The window fades in as a dialog does, over 120 ms, and out over 80 ms;
/// at once under reduced motion. It never moves.
pub const FADE_OUT: Duration = Duration::from_millis(80);

/// The two categories, in the order of the sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Appearance,
    EditorSafety,
}

impl Category {
    pub const ALL: [Self; 2] = [Self::Appearance, Self::EditorSafety];
}

/// The keys with a number field, in the order they show.
pub const NUMBER_KEYS: [Key; 4] = [
    Key::FontSize,
    Key::LineHeight,
    Key::ColumnWidth,
    Key::AutosaveDelay,
];

/// Every control of the window that takes the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Close,
    Scope(Scope),
    Category(Category),
    Theme(ThemeKey),
    Font,
    Paragraph(ParagraphKey),
    Toolbar(Toolbar),
    Smart,
    Typewriter,
    /// The dot of a field the story changes.
    Dot(Key),
}

/// The font list under `Prose font`, while it is open.
pub struct FontList {
    /// The row the keyboard is on.
    pub highlighted: usize,
    pub scroll: ScrollHandle,
}

/// The open Settings window.
pub struct SettingsPanel {
    /// The window's own focus, which keeps the focus inside it.
    pub host: FocusHandle,
    stops: Vec<(Stop, FocusHandle)>,
    /// The number fields, by key.
    pub fields: Vec<(Key, Entity<InputState>)>,
    pub font_list: Option<FontList>,
    /// The dot whose card shows.
    pub hover_dot: Option<Key>,
    pub form_scroll: ScrollHandle,
    /// The window it belongs to, for the presses of its parts.
    pub(crate) me: WeakEntity<MainWindow>,
    give_back: Option<FocusHandle>,
    opened: Instant,
    /// When the window began to fade out.
    closing: Option<Instant>,
    reduced: bool,
    _watch: Vec<Subscription>,
}

impl SettingsPanel {
    /// The focus handle of `stop`.
    pub fn stop(&self, stop: Stop) -> Option<&FocusHandle> {
        self.stops
            .iter()
            .find(|(each, _)| *each == stop)
            .map(|(_, focus)| focus)
    }

    /// The control that has the focus.
    pub fn focused_stop(&self, window: &Window) -> Option<Stop> {
        self.stops
            .iter()
            .find(|(_, focus)| focus.is_focused(window))
            .map(|(stop, _)| *stop)
    }

    pub fn field(&self, key: Key) -> Option<&Entity<InputState>> {
        self.fields
            .iter()
            .find(|(each, _)| *each == key)
            .map(|(_, field)| field)
    }

    /// The window's strength now: it fades in when it opens and out when it
    /// closes.
    pub fn opacity(&self, now: Instant) -> f32 {
        fade(
            now.saturating_duration_since(self.opened),
            self.closing
                .map(|since| now.saturating_duration_since(since)),
            self.reduced,
        )
    }

    pub fn is_closing(&self) -> bool {
        self.closing.is_some()
    }
}

/// How strong the window shows `open` after it opened, or `closing` after
/// it began to close; under reduced motion it shows or goes at once.
pub fn fade(open: Duration, closing: Option<Duration>, reduced: bool) -> f32 {
    match closing {
        Some(_) if reduced => 0.0,
        Some(gone) => 1.0 - (gone.as_secs_f32() / FADE_OUT.as_secs_f32()).min(1.0),
        None => crate::kit::dialog::dialog_opacity(open, reduced),
    }
}

/// What the form shows in `scope`: the values in effect there, and whether
/// they can be changed.
pub struct Shown {
    pub values: Settings,
    pub editable: bool,
    /// The story's own values, in its tab.
    pub own: Option<SettingsMap>,
    /// The story's own values, as Global Defaults mark them.
    pub elsewhere: Option<SettingsMap>,
    /// The story's title, for the marks of Global Defaults.
    pub title: String,
}

/// What `scope` shows, the global values being `global` and the story's
/// settings `story`.
pub fn shown_in(
    scope: Scope,
    global: &Settings,
    story: &StorySettings,
    switches: &settings_state::Switches,
    title: &str,
) -> Shown {
    let overrides = story.overrides().filter(|map| !map.is_empty()).cloned();
    let title = title.to_owned();
    match scope {
        Scope::Global => Shown {
            values: settings_state::effective(global, None, switches),
            editable: true,
            own: None,
            elsewhere: overrides,
            title,
        },
        Scope::Story => Shown {
            values: settings_state::effective(global, story.overrides(), switches),
            editable: story.is_writable(),
            own: overrides,
            elsewhere: None,
            title,
        },
    }
}

impl MainWindow {
    /// The keys that open Settings and move in the rail.
    pub(crate) fn with_settings_keys(
        &self,
        root: gpui_kit::Div,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        use crate::shell::RailStop;
        use gpui_kit::InteractiveElement;
        root.on_action(cx.listener(|this, _: &crate::OpenSettings, window, cx| {
            if this
                .settings
                .panel
                .as_ref()
                .is_some_and(|p| !p.is_closing())
            {
                this.close_settings(window, cx);
            } else if this.key_acts(crate::floating_keys::WindowKey::Other) {
                this.open_settings(window, cx);
            }
        }))
        .on_action(cx.listener(|this, _: &crate::PressRail, window, cx| {
            this.press_rail(window, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::RailUp, _, cx| {
            this.move_in_rail(RailStop::Manuscript, cx);
        }))
        .on_action(cx.listener(|this, _: &crate::RailDown, _, cx| {
            this.move_in_rail(RailStop::Settings, cx);
        }))
    }

    /// The open Settings window.
    pub fn settings_panel(&self) -> Option<&SettingsPanel> {
        self.settings.panel.as_ref()
    }

    /// The scope the Settings window shows: the story's only in a project
    /// window.
    pub fn settings_scope(&self, cx: &App) -> Scope {
        if self.has_project(cx) {
            self.settings.scope
        } else {
            Scope::Global
        }
    }

    pub fn settings_category(&self) -> Category {
        self.settings.category
    }

    /// `Ctrl+,` and the gear: opens Settings where it was last, unless
    /// something else floats over the window.
    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .settings
            .panel
            .as_ref()
            .is_some_and(|panel| !panel.is_closing())
        {
            return;
        }
        if self.overlays.controller.floating().is_some()
            || self.new_project.is_some()
            || self.picker.is_some()
        {
            return;
        }
        self.close_menu(cx);
        self.overlays.controller.open_floating(Floating::Settings);
        self.overlays
            .toast
            .update(cx, |toast, _| toast.set_raised(true));
        let give_back = self
            .settings
            .panel
            .take()
            .and_then(|panel| panel.give_back)
            .or_else(|| window.focused(cx));
        let mut watch = Vec::new();
        let mut fields = Vec::new();
        for key in NUMBER_KEYS {
            let field = cx.new(|cx| InputState::new(window, cx));
            watch.push(cx.subscribe_in(
                &field,
                window,
                move |this: &mut MainWindow, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } | InputEvent::Blur => {
                        this.commit_field(key, window, cx);
                    }
                    InputEvent::Change | InputEvent::Focus => {}
                },
            ));
            fields.push((key, field));
        }
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut stops = vec![(Stop::Close, stop(cx))];
        stops.push((Stop::Scope(Scope::Global), stop(cx)));
        stops.push((Stop::Scope(Scope::Story), stop(cx)));
        for category in Category::ALL {
            stops.push((Stop::Category(category), stop(cx)));
        }
        for theme in ThemeKey::ALL {
            stops.push((Stop::Theme(theme), stop(cx)));
        }
        stops.push((Stop::Font, stop(cx)));
        for style in ParagraphKey::ALL {
            stops.push((Stop::Paragraph(style), stop(cx)));
        }
        for toolbar in Toolbar::ALL {
            stops.push((Stop::Toolbar(toolbar), stop(cx)));
        }
        stops.push((Stop::Smart, stop(cx)));
        stops.push((Stop::Typewriter, stop(cx)));
        for key in Key::SHOWN {
            stops.push((Stop::Dot(key), stop(cx)));
        }
        gpui_kit::base::apply_system_reduce_motion(cx);
        let category = self.settings.category;
        let first = stops
            .iter()
            .find(|(each, _)| *each == Stop::Category(category))
            .map(|(_, focus)| focus.clone());
        self.settings.panel = Some(SettingsPanel {
            host: cx.focus_handle(),
            stops,
            fields,
            font_list: None,
            hover_dot: None,
            form_scroll: ScrollHandle::new(),
            me: cx.entity().downgrade(),
            give_back,
            opened: Instant::now(),
            closing: None,
            reduced: cx.reduce_motion(),
            _watch: watch,
        });
        self.refresh_fields(window, cx);
        if let Some(first) = first {
            window.focus(&first, cx);
        }
        cx.notify();
    }

    /// `Esc`, `×` and `Ctrl+,`: the font list closes first; then the window
    /// fades out, and the focus goes back where it was before it opened.
    pub(crate) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.settings.panel.as_mut() else {
            return;
        };
        if panel.is_closing() {
            return;
        }
        if panel.font_list.take().is_some() {
            if let Some(font) = panel.stop(Stop::Font).cloned() {
                window.focus(&font, cx);
            }
            cx.notify();
            return;
        }
        self.end_settings(window, cx);
        let reduced = self.settings.panel.as_ref().is_some_and(|p| p.reduced);
        if reduced {
            self.settings.panel = None;
        } else {
            // Draws the fade until it ends, then lets the window go.
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(FADE_OUT).await;
                let _ = this.update(cx, |main, cx| {
                    if main.settings.panel.as_ref().is_some_and(|p| p.is_closing()) {
                        main.settings.panel = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Closes Settings at once, as the window or the project closes: the
    /// field being typed in is committed first.
    pub(crate) fn close_settings_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.panel.is_none() {
            return;
        }
        if self
            .settings
            .panel
            .as_ref()
            .is_some_and(|p| !p.is_closing())
        {
            self.end_settings(window, cx);
        }
        self.settings.panel = None;
        cx.notify();
    }

    /// Ends the number being typed before the scope, the category or the
    /// window changes: it is committed to the scope and the field it was
    /// typed in, and the focus goes to `to`, so no later blur can write it
    /// anywhere else.
    fn end_draft(&mut self, to: Option<FocusHandle>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.settings.panel.as_ref() else {
            return;
        };
        let typing = panel
            .fields
            .iter()
            .find(|(_, field)| field.focus_handle(cx).is_focused(window))
            .map(|(key, _)| *key);
        let to = to.unwrap_or_else(|| panel.host.clone());
        if let Some(key) = typing {
            self.commit_field(key, window, cx);
            window.focus(&to, cx);
        }
    }

    fn end_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_draft(None, window, cx);
        let Some(panel) = self.settings.panel.as_mut() else {
            return;
        };
        panel.closing = Some(Instant::now());
        panel.font_list = None;
        panel.hover_dot = None;
        let give_back = panel.give_back.take();
        self.overlays.controller.close_floating();
        self.overlays
            .toast
            .update(cx, |toast, _| toast.set_raised(false));
        match give_back {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
    }

    /// What the form shows now.
    pub(crate) fn settings_shown(&self, cx: &App) -> Shown {
        shown_in(
            self.settings_scope(cx),
            &self.settings.global(),
            self.story_settings(cx),
            &self.settings.switches,
            self.session.read(cx).title().unwrap_or_default(),
        )
    }

    /// Sets `key` to `value` in the scope the form shows.
    pub(crate) fn set_from_form(
        &mut self,
        key: Key,
        value: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settings_shown(cx).editable {
            return;
        }
        let scope = self.settings_scope(cx);
        self.change_setting(scope, key, value, window, cx);
        self.refresh_fields(window, cx);
    }

    /// A dot's Reset: the story's own value goes, and the focus goes to
    /// the field.
    pub(crate) fn reset_from_form(
        &mut self,
        key: Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reset_story_setting(key, window, cx);
        if let Some(panel) = self.settings.panel.as_mut() {
            panel.hover_dot = None;
        }
        self.refresh_fields(window, cx);
        self.focus_field_of(key, window, cx);
    }

    /// Gives the focus to the control of `key`.
    fn focus_field_of(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let values = self.settings_shown(cx).values;
        let Some(panel) = self.settings.panel.as_ref() else {
            return;
        };
        let focus = match key {
            Key::Theme => panel.stop(Stop::Theme(values.theme)).cloned(),
            Key::ProseFont => panel.stop(Stop::Font).cloned(),
            Key::ParagraphStyle => panel.stop(Stop::Paragraph(values.paragraph_style)).cloned(),
            Key::FormattingToolbar => panel
                .stop(Stop::Toolbar(values.formatting_toolbar))
                .cloned(),
            Key::SmartTypography => panel.stop(Stop::Smart).cloned(),
            Key::TypewriterCentering => panel.stop(Stop::Typewriter).cloned(),
            _ => panel.field(key).map(|field| field.focus_handle(cx)),
        };
        if let Some(focus) = focus {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// Enter or the focus leaving a number field: a number is rounded to
    /// the step and set inside its limits; anything else puts the value in
    /// effect back.
    pub(crate) fn commit_field(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self
            .settings
            .panel
            .as_ref()
            .and_then(|panel| panel.field(key).cloned())
        else {
            return;
        };
        let typed = field.read(cx).value().to_string();
        let shown = self.settings_shown(cx);
        if let (Some(number), true) = (key.entry(&typed), shown.editable)
            && shown.values.get(key) != Value::Number(number)
        {
            let scope = self.settings_scope(cx);
            self.change_setting(scope, key, Value::Number(number), window, cx);
        }
        let shown = self.settings_shown(cx);
        if let Value::Number(number) = shown.values.get(key) {
            let text = key.format(number);
            if field.read(cx).value().as_ref() != text {
                field.update(cx, |field, cx| field.set_value(text, window, cx));
            }
        }
    }

    /// Puts the value in effect in every number field the writer is not
    /// typing in, and makes them read-only where nothing can be changed.
    pub(crate) fn refresh_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.settings_shown(cx);
        let Some(panel) = self.settings.panel.as_ref() else {
            return;
        };
        let fields = panel.fields.clone();
        for (key, field) in fields {
            let focused = field.focus_handle(cx).is_focused(window);
            let Value::Number(number) = shown.values.get(key) else {
                continue;
            };
            let text = key.format(number);
            field.update(cx, |field, cx| {
                field.set_disabled(!shown.editable, cx);
                if !focused && field.value().as_ref() != text {
                    field.set_value(text, window, cx);
                }
            });
        }
    }

    /// Shows `scope` in the form.
    pub(crate) fn choose_scope(
        &mut self,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_project(cx) {
            return;
        }
        let tab = self
            .settings
            .panel
            .as_ref()
            .and_then(|panel| panel.stop(Stop::Scope(scope)).cloned());
        self.end_draft(tab, window, cx);
        self.settings.scope = scope;
        if let Some(panel) = self.settings.panel.as_mut() {
            panel.font_list = None;
            panel.hover_dot = None;
        }
        self.refresh_fields(window, cx);
        cx.notify();
    }

    pub(crate) fn choose_category(
        &mut self,
        category: Category,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = self
            .settings
            .panel
            .as_ref()
            .and_then(|panel| panel.stop(Stop::Category(category)).cloned());
        self.end_draft(row, window, cx);
        self.settings.category = category;
        if let Some(panel) = self.settings.panel.as_mut() {
            panel.font_list = None;
            panel.hover_dot = None;
        }
        cx.notify();
    }

    /// Opens or closes the font list; it opens on the font in effect.
    pub(crate) fn toggle_font_list(&mut self, cx: &mut Context<Self>) {
        let shown = self.settings_shown(cx);
        if !shown.editable {
            return;
        }
        let fonts = self.settings.fonts(cx);
        let Some(panel) = self.settings.panel.as_mut() else {
            return;
        };
        if panel.font_list.take().is_none() {
            let highlighted = fonts
                .iter()
                .position(|font| font.as_ref() == shown.values.prose_font.trim())
                .unwrap_or(0);
            let scroll = ScrollHandle::new();
            scroll.scroll_to_item(highlighted);
            panel.font_list = Some(FontList {
                highlighted,
                scroll,
            });
        }
        cx.notify();
    }

    /// Moves the font list's highlight `by` rows, inside the list.
    pub(crate) fn move_font_highlight(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.settings.fonts(cx).len();
        let Some(list) = self
            .settings
            .panel
            .as_mut()
            .and_then(|panel| panel.font_list.as_mut())
        else {
            return;
        };
        let last = count.saturating_sub(1) as isize;
        list.highlighted = (list.highlighted as isize + by).clamp(0, last) as usize;
        list.scroll.scroll_to_item(list.highlighted);
        cx.notify();
    }

    /// Chooses the font at `index` of the list, which closes.
    pub(crate) fn choose_font(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fonts = self.settings.fonts(cx);
        let Some(font) = fonts.get(index).cloned() else {
            return;
        };
        if let Some(panel) = self.settings.panel.as_mut() {
            panel.font_list = None;
            if let Some(focus) = panel.stop(Stop::Font).cloned() {
                window.focus(&focus, cx);
            }
        }
        self.set_from_form(Key::ProseFont, Value::Font(font.to_string()), window, cx);
    }

    /// Enter or Space on the control that has the focus.
    pub(crate) fn press_settings_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.settings.panel.as_ref() else {
            return;
        };
        let Some(stop) = panel.focused_stop(window) else {
            return;
        };
        if let (Some(list), Stop::Font) = (panel.font_list.as_ref(), stop) {
            let index = list.highlighted;
            self.choose_font(index, window, cx);
            return;
        }
        let values = self.settings_shown(cx).values;
        match stop {
            Stop::Close => self.close_settings(window, cx),
            Stop::Scope(scope) => self.choose_scope(scope, window, cx),
            Stop::Category(category) => self.choose_category(category, window, cx),
            Stop::Theme(theme) => self.set_from_form(Key::Theme, Value::Theme(theme), window, cx),
            Stop::Font => self.toggle_font_list(cx),
            Stop::Paragraph(style) => {
                self.set_from_form(Key::ParagraphStyle, Value::Paragraph(style), window, cx);
            }
            Stop::Toolbar(toolbar) => {
                self.set_from_form(Key::FormattingToolbar, Value::Toolbar(toolbar), window, cx);
            }
            Stop::Smart => self.set_from_form(
                Key::SmartTypography,
                Value::Flag(!values.smart_typography),
                window,
                cx,
            ),
            Stop::Typewriter => self.set_from_form(
                Key::TypewriterCentering,
                Value::Flag(!values.typewriter_centering),
                window,
                cx,
            ),
            Stop::Dot(key) => self.reset_from_form(key, window, cx),
        }
    }

    /// The arrow keys: inside the font list they move its highlight; in a
    /// group of choices they move to the one before or after and choose it.
    pub(crate) fn arrow_in_settings(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self.settings.panel.as_ref() else {
            return false;
        };
        if panel.font_list.is_some() {
            self.move_font_highlight(if forward { 1 } else { -1 }, cx);
            return true;
        }
        let step = |all: &[Stop], at: Stop| {
            let index = all.iter().position(|each| *each == at)?;
            let next = if forward {
                (index + 1).min(all.len() - 1)
            } else {
                index.saturating_sub(1)
            };
            Some(all[next])
        };
        let next = match panel.focused_stop(window) {
            Some(at @ Stop::Category(_)) => step(&Category::ALL.map(Stop::Category), at),
            Some(at @ Stop::Theme(_)) => step(&ThemeKey::ALL.map(Stop::Theme), at),
            Some(at @ Stop::Paragraph(_)) => step(&ParagraphKey::ALL.map(Stop::Paragraph), at),
            Some(at @ Stop::Toolbar(_)) => step(&Toolbar::ALL.map(Stop::Toolbar), at),
            Some(at @ Stop::Scope(_)) if self.has_project(cx) => {
                step(&[Scope::Global, Scope::Story].map(Stop::Scope), at)
            }
            _ => None,
        };
        let Some(next) = next else {
            return false;
        };
        if let Some(focus) = panel.stop(next).cloned() {
            window.focus(&focus, cx);
        }
        self.press_settings_stop(window, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fade in and out, and no fade under reduced motion.
    #[test]
    fn the_window_fades_in_over_120_ms_and_out_over_80_ms() {
        let ms = Duration::from_millis;
        assert_eq!(fade(ms(0), None, false), 0.0);
        assert!(fade(ms(60), None, false) > 0.5, "it eases out");
        assert_eq!(fade(ms(120), None, false), 1.0);
        assert_eq!(fade(ms(500), Some(ms(0)), false), 1.0);
        assert!((fade(ms(500), Some(ms(40)), false) - 0.5).abs() < 1e-6);
        assert_eq!(fade(ms(500), Some(ms(80)), false), 0.0);
        assert_eq!(fade(ms(0), None, true), 1.0);
        assert_eq!(fade(ms(0), Some(ms(0)), true), 0.0);
    }

    /// What each scope shows: the values, whether they change, and the
    /// marks of the story's own values.
    #[test]
    fn each_scope_shows_its_values_and_its_marks() {
        let global = Settings::default();
        let mut own = SettingsMap::default();
        own.insert(Key::FontSize, Value::Number(20.0));
        let story = StorySettings::Readable(estel_io::story_config::StoryConfig {
            settings: own.clone(),
            ..Default::default()
        });
        let switches = settings_state::Switches::default();
        let in_global = shown_in(Scope::Global, &global, &story, &switches, "Salt");
        assert_eq!(in_global.values.font_size, 16.5);
        assert!(in_global.editable && in_global.own.is_none());
        assert_eq!(in_global.elsewhere.as_ref(), Some(&own));
        let in_story = shown_in(Scope::Story, &global, &story, &switches, "Salt");
        assert_eq!(in_story.values.font_size, 20.0);
        assert!(in_story.editable && in_story.elsewhere.is_none());
        assert_eq!(in_story.own.as_ref(), Some(&own));
        let damaged = StorySettings::Damaged("bad".into());
        let in_damaged = shown_in(Scope::Story, &global, &damaged, &switches, "Salt");
        assert_eq!(in_damaged.values, global);
        assert!(!in_damaged.editable && in_damaged.own.is_none());
        let missing = shown_in(
            Scope::Story,
            &global,
            &StorySettings::Missing,
            &switches,
            "",
        );
        assert!(missing.editable && missing.own.is_none());
    }
}
