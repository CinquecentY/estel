//! Quick Open and the Command Palette: one floating surface in two modes.
//! Quick Open finds a scene by a few letters of its title; typing `>` turns
//! it into the Command Palette, which runs any command by its name. This
//! module opens, switches, closes and runs; `view` draws.

pub mod view;

use estel_core::fuzzy::{Fuzzy, Hit};
use estel_io::creation::{Kind, Origin};
use estel_workspace::outline::{Scope, scene_name};
use estel_workspace::overlay::Floating;
use estel_workspace::tabs::{Opening, Workspace};
use gpui_kit::base::input::{InputEvent, InputState};
use std::rc::Rc;

use gpui_kit::base::VirtualListScrollHandle;
use gpui_kit::{
    AppContext, Context, Entity, FocusHandle, Focusable, Pixels, ScrollStrategy, Size,
    Subscription, Window, px, size,
};

use crate::MainWindow;
use crate::commands::{COMMANDS, Command, Run, Situation, When, can_act, command};
use crate::floating_keys::{Over, WindowKey};
use crate::panes::Then;

/// How many recent commands show.
pub const RECENT_SHOWN: usize = 3;

/// What the surface finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Scenes,
    Commands,
}

/// The two groups of the Command Palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Recent,
    All,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A scene: what it opens, its title, the names of its containers and
    /// the matched letters of its title.
    Scene {
        scope: Scope,
        title: String,
        path: String,
        letters: Vec<std::ops::Range<usize>>,
    },
    /// The query matches nothing.
    NoMatches,
    Label(Group),
    /// A command, by its place in the table, with the matched letters of
    /// its name.
    Command {
        index: usize,
        letters: Vec<std::ops::Range<usize>>,
    },
}

impl Row {
    /// Whether the keyboard can stand on the row.
    pub fn selectable(&self) -> bool {
        matches!(self, Row::Scene { .. } | Row::Command { .. })
    }
}

/// A scene Quick Open can find.
#[derive(Debug, Clone)]
pub struct SceneCandidate {
    pub scope: Scope,
    pub title: String,
    pub path: String,
}

/// The rows of the Command Palette for `query`: "Recently used" (the newest
/// [`RECENT_SHOWN`] commands of `recent` that this build knows and that can
/// act), then "All commands" (every other command that can act,
/// alphabetically). A query filters both groups and sorts each by score;
/// an empty group shows no label. Nothing at all shows "No matches".
pub fn command_rows(
    query: &str,
    recent: &[String],
    can: impl Fn(&Command) -> bool,
    fuzzy: &mut Fuzzy,
) -> Vec<Row> {
    let index_of = |wanted: &Command| COMMANDS.iter().position(|c| std::ptr::eq(c, wanted));
    let mut recents: Vec<usize> = Vec::new();
    for id in recent {
        if recents.len() == RECENT_SHOWN {
            break;
        }
        if let Some(found) = command(id).filter(|c| can(c)).and_then(index_of)
            && !recents.contains(&found)
        {
            recents.push(found);
        }
    }
    let mut others: Vec<usize> = (0..COMMANDS.len())
        .filter(|index| !recents.contains(index) && can(&COMMANDS[*index]))
        .collect();
    others.sort_by_key(|index| COMMANDS[*index].name.to_lowercase());
    let mut rows = Vec::new();
    for (group, members) in [(Group::Recent, recents), (Group::All, others)] {
        let hits = fuzzy.rank(query, members.iter().map(|index| COMMANDS[*index].name));
        if hits.is_empty() {
            continue;
        }
        rows.push(Row::Label(group));
        rows.extend(
            hits.into_iter()
                .map(|Hit { index, letters, .. }| Row::Command {
                    index: members[index],
                    letters,
                }),
        );
    }
    if rows.is_empty() {
        rows.push(Row::NoMatches);
    }
    rows
}

/// The rows of Quick Open for `query` over `candidates`: every scene in
/// reading order for a blank query, else the matches best first.
pub fn scene_rows(query: &str, candidates: &[SceneCandidate], fuzzy: &mut Fuzzy) -> Vec<Row> {
    let hits = fuzzy.rank(query, candidates.iter().map(|c| c.title.as_str()));
    if hits.is_empty() {
        return vec![Row::NoMatches];
    }
    hits.into_iter()
        .map(|hit| {
            let candidate = &candidates[hit.index];
            Row::Scene {
                scope: candidate.scope.clone(),
                title: candidate.title.clone(),
                path: candidate.path.clone(),
                letters: hit.letters,
            }
        })
        .collect()
}

/// The open surface.
pub struct Palette {
    pub mode: Mode,
    pub input: Entity<InputState>,
    pub rows: Vec<Row>,
    /// The row the keyboard stands on.
    pub highlighted: Option<usize>,
    pub scroll: VirtualListScrollHandle,
    /// The height each row takes in the list, the gap under it included.
    pub sizes: Rc<Vec<Size<Pixels>>>,
    /// On the Launcher it only runs commands.
    pub launcher: bool,
    give_back: Option<FocusHandle>,
    candidates: Vec<SceneCandidate>,
    situation: Situation,
    fuzzy: Fuzzy,
    _watch: Subscription,
}

impl Palette {
    /// The query: the field's text.
    pub fn query(&self, cx: &gpui_kit::App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn first_selectable(&self) -> Option<usize> {
        self.rows.iter().position(Row::selectable)
    }

    /// The row `steps` selectable rows away from the highlighted one,
    /// stopping at either end.
    fn stepped(&self, steps: isize) -> Option<usize> {
        let selectable: Vec<usize> = (0..self.rows.len())
            .filter(|index| self.rows[*index].selectable())
            .collect();
        let at = self
            .highlighted
            .and_then(|row| selectable.iter().position(|each| *each == row))?;
        let to = (at as isize + steps).clamp(0, selectable.len() as isize - 1);
        selectable.get(to as usize).copied()
    }
}

impl MainWindow {
    /// The open palette.
    pub fn palette(&self) -> Option<&Palette> {
        self.overlays.palette.as_ref()
    }

    /// The palette keys: they open their mode, switch an open palette to
    /// it, or close the palette when it already shows it. Over a dialog
    /// that waits for an answer they do nothing; over Settings it closes
    /// first, the number being typed committed; a menu closes, a picker
    /// and a name field settle as a press outside does.
    pub(crate) fn palette_key(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if !self.key_acts(WindowKey::Palette) {
            return;
        }
        if let Some(palette) = &self.overlays.palette {
            if palette.mode == mode || palette.launcher {
                self.close_palette(window, cx);
            } else {
                self.switch_palette(mode, window, cx);
            }
            return;
        }
        match self.over() {
            Over::Settings => {
                self.close_settings_now(window, cx);
                self.close_about(window, cx);
            }
            Over::Menu => {
                self.close_menu_now(window, cx);
                self.end_naming(true, false, window, cx);
            }
            Over::Nothing | Over::Palette | Over::Answer => {}
        }
        self.commit_chronology(cx);
        self.open_palette(mode, window, cx);
    }

    fn open_palette(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let launcher = !self.has_project(cx);
        let mode = if launcher { Mode::Commands } else { mode };
        let give_back = window.focused(cx);
        self.overlays.controller.open_floating(Floating::Palette);
        self.overlays.fading = None;
        let input = cx.new(|cx| InputState::new(window, cx));
        let watch = cx.subscribe_in(
            &input,
            window,
            |this: &mut MainWindow, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.palette_query_changed(window, cx),
                InputEvent::PressEnter { .. } => this.run_highlighted(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        let candidates = if launcher {
            Vec::new()
        } else {
            self.scene_candidates(cx)
        };
        self.overlays.palette = Some(Palette {
            mode,
            input: input.clone(),
            rows: Vec::new(),
            highlighted: None,
            scroll: VirtualListScrollHandle::new(),
            sizes: Rc::default(),
            launcher,
            give_back,
            candidates,
            situation: self.situation(window, cx),
            fuzzy: Fuzzy::new(),
            _watch: watch,
        });
        self.refresh_palette(cx);
        self.title_bar
            .update(cx, |bar, cx| bar.show_quick_open(mode == Mode::Scenes, cx));
        window.focus(&input.focus_handle(cx), cx);
        cx.notify();
    }

    /// Switches the open palette to `mode`, the query emptied.
    fn switch_palette(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = self.overlays.palette.as_mut() else {
            return;
        };
        palette.mode = mode;
        let input = palette.input.clone();
        input.update(cx, |field, cx| field.set_value("", window, cx));
        self.refresh_palette(cx);
        self.title_bar
            .update(cx, |bar, cx| bar.show_quick_open(mode == Mode::Scenes, cx));
        cx.notify();
    }

    /// A `>` typed first in Quick Open turns it into the Command Palette;
    /// the `>` stands before the field from then on.
    fn palette_query_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = self.overlays.palette.as_ref() else {
            return;
        };
        let query = palette.query(cx);
        if let Some(rest) = query.strip_prefix('>') {
            if palette.mode == Mode::Scenes {
                self.switch_palette(Mode::Commands, window, cx);
            }
            if let Some(palette) = self.overlays.palette.as_ref() {
                let rest = rest.to_owned();
                palette
                    .input
                    .update(cx, |field, cx| field.set_value(rest, window, cx));
            }
        }
        self.refresh_palette(cx);
        cx.notify();
    }

    /// Backspace in an empty field of the Command Palette goes back to
    /// Quick Open, except on the Launcher.
    pub(crate) fn palette_backspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let back = self.overlays.palette.as_ref().is_some_and(|palette| {
            palette.mode == Mode::Commands && !palette.launcher && palette.query(cx).is_empty()
        });
        if back {
            self.switch_palette(Mode::Scenes, window, cx);
        }
        back
    }

    /// Lists the rows of the query and puts the keyboard on the first.
    fn refresh_palette(&mut self, cx: &mut Context<Self>) {
        let recent = self.recent_commands();
        let Some(palette) = self.overlays.palette.as_mut() else {
            return;
        };
        let query = palette.input.read(cx).value().to_string();
        #[cfg(feature = "driver")]
        let started = std::time::Instant::now();
        palette.rows = match palette.mode {
            Mode::Scenes => scene_rows(&query, &palette.candidates, &mut palette.fuzzy),
            Mode::Commands => {
                let situation = &palette.situation;
                let launcher = palette.launcher;
                command_rows(
                    &query,
                    &recent,
                    |command| {
                        if launcher {
                            command.when == When::Anywhere
                        } else {
                            can_act(command.when, situation)
                        }
                    },
                    &mut palette.fuzzy,
                )
            }
        };
        #[cfg(feature = "driver")]
        crate::probe::matched(started.elapsed());
        palette.highlighted = palette.first_selectable();
        let count = palette.rows.len();
        palette.sizes = Rc::new(
            palette
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let gap = if index + 1 < count {
                        view::ROW_GAP
                    } else {
                        0.0
                    };
                    size(px(0.0), px(view::row_height(row, palette.mode) + gap))
                })
                .collect(),
        );
        palette.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Moves the keyboard `steps` selectable rows, stopping at the ends.
    pub(crate) fn step_palette(&mut self, steps: isize, cx: &mut Context<Self>) {
        let Some(palette) = self.overlays.palette.as_mut() else {
            return;
        };
        if let Some(row) = palette.stepped(steps) {
            palette.highlighted = Some(row);
            palette.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    /// Puts the keyboard on `row`, as the pointer does when it rests there.
    pub(crate) fn highlight_palette_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(palette) = self.overlays.palette.as_mut()
            && palette.rows.get(row).is_some_and(Row::selectable)
            && palette.highlighted != Some(row)
        {
            palette.highlighted = Some(row);
            cx.notify();
        }
    }

    /// Enter: runs the highlighted row.
    pub(crate) fn run_highlighted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self
            .overlays
            .palette
            .as_ref()
            .and_then(|palette| palette.highlighted)
            .unwrap_or(usize::MAX);
        self.run_palette_row(row, window, cx);
    }

    /// Runs row `row`: a scene opens in the active pane; a command runs
    /// after the palette closed and the focus went back.
    pub(crate) fn run_palette_row(
        &mut self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chosen) = self
            .overlays
            .palette
            .as_ref()
            .and_then(|palette| palette.rows.get(row).cloned())
        else {
            return;
        };
        match chosen {
            Row::Scene { scope, .. } => {
                self.close_palette(window, cx);
                let pane = self.panes.workspace.active_pane();
                self.change_tabs(Then::FocusPage, window, cx, |w| {
                    w.open(pane, scope, Opening::Preview)
                });
            }
            Row::Command { index, .. } => {
                let command = &COMMANDS[index];
                self.remember_command(command.id);
                self.close_palette(window, cx);
                match command.run {
                    Run::Action(make) => {
                        if command.when.on_page() {
                            self.focus_page(window, cx);
                        }
                        window.dispatch_action(make(), cx);
                    }
                    Run::Window(run) => run(self, window, cx),
                }
            }
            Row::NoMatches | Row::Label(_) => {}
        }
    }

    /// `Esc`, a press outside, or the key of the mode shown: the palette
    /// goes at once and the focus goes back where it was, the caret with it.
    pub(crate) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = self.overlays.palette.take() else {
            return;
        };
        self.overlays.controller.close_floating();
        self.title_bar
            .update(cx, |bar, cx| bar.show_quick_open(false, cx));
        match palette.give_back {
            Some(focus) => window.focus(&focus, cx),
            None => self.focus_page(window, cx),
        }
        cx.notify();
    }

    /// Closes the palette as a tab, the project or the window closes.
    pub(crate) fn close_palette_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
    }

    /// The commands run from the palette, newest first.
    fn recent_commands(&self) -> Vec<String> {
        if let Some(list) = &self.overlays.recent {
            return list.clone();
        }
        self.config
            .as_ref()
            .and_then(|config| config.recent_commands())
            .map(<[String]>::to_vec)
            .unwrap_or_default()
    }

    /// Notes that `id` ran from the palette, in memory and in `config.yaml`.
    fn remember_command(&mut self, id: &str) {
        let list = estel_io::config::remember(&self.recent_commands(), id);
        self.overlays.recent = Some(list.clone());
        if let Some(config) = self.config.as_mut() {
            config.remember_commands(list);
        }
    }

    /// The scenes of the reading order, by the tree's names, with the
    /// short names of their containers.
    fn scene_candidates(&self, cx: &gpui_kit::App) -> Vec<SceneCandidate> {
        let session = self.session.read(cx);
        let outline = session.outline();
        outline
            .scenes()
            .iter()
            .map(|id| SceneCandidate {
                scope: Scope::Scene(id.clone()),
                title: scene_name(session.scene_title(id).as_deref()),
                path: outline
                    .containers_of(id)
                    .iter()
                    .filter_map(|container| outline.short_name(container))
                    .collect::<Vec<_>>()
                    .join(" \u{203A} "),
            })
            .collect()
    }

    /// What the window is like, for what the commands can do.
    fn situation(&self, window: &Window, cx: &gpui_kit::App) -> Situation {
        if !self.has_project(cx) {
            return Situation::default();
        }
        let session = self.session.read(cx);
        let scenes = !session.outline().scenes().is_empty();
        let origin = Origin::Plus {
            selected: self.selected_row(cx),
        };
        let makeable = [Kind::Scene, Kind::Chapter, Kind::Arc]
            .into_iter()
            .filter(|kind| session.placeable(*kind, &origin))
            .collect();
        if !scenes {
            // A project with no scene shows its own page and no tab.
            return Situation {
                project: true,
                makeable,
                panes: 1,
                ..Situation::default()
            };
        }
        let workspace = &self.panes.workspace;
        let pane = workspace.active_pane();
        let active = workspace.panes()[pane].active();
        let tab = active.map(|index| {
            let (others, right) = workspace.closable(pane, index);
            (workspace.panes()[pane].tabs()[index].preview, others, right)
        });
        let panes = workspace.panes().len();
        let focus_pane = (0..panes).find(|&p| self.pane_has_focus(p, window, cx));
        let mut situation = Situation {
            project: true,
            scenes,
            makeable,
            tab,
            panes,
            page: tab.is_some() && !self.peek_shows(pane),
            shown: tab.is_some(),
            peek: tab.is_some() && self.peek_shows(pane),
            focus_pane,
            zen: self.zen_on(),
            ..Situation::default()
        };
        if let Some(page) = self.panes.shown(pane).filter(|_| tab.is_some()) {
            let page = page.read(cx);
            situation.undo = page.can_undo(cx);
            situation.redo = page.can_redo(cx);
            situation.selection = page
                .selection()
                .is_some_and(|selection| selection.anchor != selection.head);
            situation.style = Some(page.format_state(cx).style);
        }
        situation
    }

    /// Runs `change` on the active tab of the active pane, if there is one.
    pub(crate) fn with_active_tab(&mut self, change: impl FnOnce(&mut Self, usize, usize)) {
        let pane = self.panes.workspace.active_pane();
        if let Some(index) = self.panes.workspace.panes()[pane].active() {
            change(self, pane, index);
        }
    }

    /// Gives the title bar its Quick Open icon, which opens Quick Open as
    /// its key does.
    pub(crate) fn hook_quick_open(&mut self, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let icon = crate::title_bar::QuickOpenIcon {
            press: Rc::new(move |window, cx| {
                let _ = this.update(cx, |main, cx| main.palette_key(Mode::Scenes, window, cx));
            }),
            tooltips: self.tooltips.clone(),
        };
        let toggle = {
            let this = cx.entity().downgrade();
            let open = cx.entity().downgrade();
            crate::title_bar::DockToggle {
                icon: crate::title_bar::QuickOpenIcon {
                    press: Rc::new(move |window, cx| {
                        let _ = this.update(cx, |main, cx| main.toggle_left_dock(window, cx));
                    }),
                    tooltips: self.tooltips.clone(),
                },
                open: Rc::new(move |cx| {
                    open.upgrade()
                        .is_some_and(|main| main.read(cx).shell.left.open)
                }),
            }
        };
        self.title_bar.update(cx, |bar, _| {
            bar.set_quick_open(icon);
            bar.set_dock_toggle(toggle);
        });
    }

    /// `Open Full Manuscript`: as the tree's pinned row opens it.
    pub(crate) fn open_full_manuscript(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.workspace.active_pane();
        self.change_tabs(Then::FocusPage, window, cx, |w| {
            w.open(pane, Scope::Manuscript, Opening::Preview)
        });
    }

    /// `New Scene`, `New Chapter`, `New Arc`: as the tree's `+` makes them;
    /// a closed dock opens to show the name field.
    pub(crate) fn make_from_palette(
        &mut self,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shell.left.open = true;
        let origin = Origin::Plus {
            selected: self.selected_row(cx),
        };
        self.start_naming(kind, origin, window, cx);
    }

    /// `Filter Manuscript`: a closed dock opens, then the `/` filter.
    pub(crate) fn filter_from_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell.left.open = true;
        self.open_filter(window, cx);
    }

    /// Runs `change` on the active tab of the active pane, then gives its
    /// page the focus.
    pub(crate) fn on_active_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: fn(&mut Workspace, usize, usize),
    ) {
        let pane = self.panes.workspace.active_pane();
        let Some(index) = self.panes.workspace.panes()[pane].active() else {
            return;
        };
        self.change_tabs(Then::FocusPage, window, cx, |w| change(w, pane, index));
    }
}

#[cfg(test)]
mod tests;
