//! Making a new scene, chapter or arc from the Manuscript tree: the `+`
//! menu and a container row's menu, and the row that is named before
//! anything is written.
//!
//! The new row shows at once at its place, its name field open and focused.
//! Enter, or the field losing the focus, settles the name; `Esc`, or a name
//! left empty or blank, keeps the default. Only then is the creation written,
//! by the session. A new scene then opens as a permanent tab with the focus
//! in its page; after Enter on a new container the tree has the focus on its
//! row.

use std::rc::Rc;

use estel_io::creation::{Kind, Origin};
use estel_workspace::Preview;
use estel_workspace::outline::{Item, Scope};
use estel_workspace::tabs::Opening;
use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EntityId, Focusable, InteractiveElement,
    IntoElement, ParentElement, Role, ScrollStrategy, StatefulInteractiveElement, Styled,
    Subscription, TestSupportExt, Window, div, px,
};

use crate::MainWindow;
use crate::kit::menu::{Area, MenuEntry, MenuItem, MenuSpec};
use crate::shown_text as shown;
use crate::theme::{ActiveTheme, Token};

/// The key context of the name field, in which Tab and Shift+Tab are
/// taken so that the keys never move the focus out of it, and the page's
/// chord does nothing.
const NAME_CONTEXT: &str = "TreeNameField";

gpui_kit::actions!(estel, [StayInNameField]);

/// Binds the keys the name field keeps to itself.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        gpui_kit::KeyBinding::new("tab", StayInNameField, Some(NAME_CONTEXT)),
        gpui_kit::KeyBinding::new("shift-tab", StayInNameField, Some(NAME_CONTEXT)),
        // The page's chord does nothing here, and its second key is no text.
        gpui_kit::KeyBinding::new("ctrl-k m", StayInNameField, Some(NAME_CONTEXT)),
    ]);
}

/// The width of the menus that make new rows, as the design draws them.
pub const NEW_MENU_WIDTH: f32 = 164.0;
/// The name field: its height, the space inside it, its border and the
/// glow round it.
const FIELD: f32 = 22.0;
const FIELD_PADDING: f32 = 6.0;
const FIELD_BORDER: f32 = 1.0;
const GLOW: f32 = 3.0;
const GLOW_ALPHA: f32 = 0.18;
const RADIUS: f32 = 4.0;

/// A new row being named.
pub struct Naming {
    pub kind: Kind,
    pub origin: Origin,
    /// The reading order as it will be.
    pub preview: Preview,
    pub field: Entity<InputState>,
    /// The writer changed what the field holds.
    edited: bool,
    _watch: Subscription,
    _left: Subscription,
}

/// The element id of the name field.
pub const NAME_FIELD: &str = "tree-name-field";

/// What the name field holds when it opens: the default words of the kind.
pub fn first_words(kind: Kind) -> &'static str {
    match kind {
        Kind::Scene => shown::UNTITLED_SCENE,
        Kind::Chapter => shown::NEW_CHAPTER,
        Kind::Arc => shown::NEW_ARC,
    }
}

/// The containers above the node `id` among `items`.
fn ancestors(items: &[Item], id: &str) -> Option<Vec<String>> {
    for item in items {
        match item {
            Item::Scene(scene) if scene == id => return Some(Vec::new()),
            Item::Container { id: own, children } => {
                if own == id {
                    return Some(Vec::new());
                }
                if let Some(mut above) = ancestors(children, id) {
                    above.insert(0, own.clone());
                    return Some(above);
                }
            }
            Item::Scene(_) => {}
        }
    }
    None
}

impl MainWindow {
    /// The new row being named, when there is one.
    pub fn naming(&self) -> Option<&Naming> {
        self.tree.naming.as_ref()
    }

    /// Whether `scope` is the row being named.
    pub(crate) fn is_naming(&self, scope: &Scope) -> bool {
        self.tree.naming.as_ref().is_some_and(|naming| match scope {
            Scope::Container(id) | Scope::Scene(id) => *id == naming.preview.id,
            Scope::Manuscript => false,
        })
    }

    /// What `+` and a row's menu count as selected: the tree's focus row,
    /// else the active row; the pinned row is nothing.
    pub(crate) fn selected_row(&self, cx: &App) -> Option<String> {
        match self.tree.model.focus() {
            Some(Scope::Manuscript) => None,
            Some(Scope::Container(id) | Scope::Scene(id)) => Some(id.clone()),
            None => match self.tree_active(cx) {
                (true, _) => None,
                (false, scene) => scene,
            },
        }
    }

    /// The menu of `+` (`row` is `None`) or of the container row `row`, at
    /// `anchor`.
    pub(crate) fn open_new_menu(
        &mut self,
        row: Option<String>,
        anchor: Area,
        by_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = match row {
            Some(id) => Origin::Row(id),
            None => Origin::Plus {
                selected: self.selected_row(cx),
            },
        };
        let session = self.session.read(cx);
        let kinds = [
            (Kind::Scene, "file-text", shown::NEW_SCENE),
            (Kind::Chapter, "folder-simple", shown::NEW_CHAPTER),
            (Kind::Arc, "folders", shown::NEW_ARC),
        ];
        let this = cx.entity().downgrade();
        let mut entries = Vec::new();
        // A container's menu leaves out what it cannot make there; `+`
        // shows all three, one it cannot make for the selection as muted.
        let offered = match &origin {
            Origin::Row(id) => session.offered(id),
            Origin::Plus { .. } => Vec::new(),
        };
        for (kind, icon, label) in kinds {
            let possible = match &origin {
                Origin::Row(_) => offered.contains(&kind),
                Origin::Plus { .. } => session.placeable(kind, &origin),
            };
            if !possible && matches!(origin, Origin::Row(_)) {
                continue;
            }
            let (this, origin) = (this.clone(), origin.clone());
            let action = Rc::new(move |window: &mut Window, cx: &mut App| {
                // The window is busy with the menu's close; the item acts
                // right after.
                let (this, origin) = (this.clone(), origin.clone());
                window.defer(cx, move |window, cx| {
                    let _ = this.update(cx, |main, cx| {
                        main.start_naming(kind, origin, window, cx);
                    });
                });
            }) as crate::kit::menu::MenuAction;
            entries.push(MenuEntry::Item(MenuItem {
                icon: Some(icon),
                label: label.into(),
                shortcut: None,
                action,
                muted: !possible,
            }));
        }
        if entries.is_empty() {
            return;
        }
        let from_plus = matches!(origin, Origin::Plus { .. });
        let menu = MenuSpec {
            name: shown::NEW_MENU.into(),
            entries,
            width: NEW_MENU_WIDTH,
        };
        self.open_menu(menu, anchor, by_key, window, cx);
        let opened = self
            .overlays
            .menu
            .as_ref()
            .map(|menu| menu.view.entity_id());
        self.tree.plus_menu = if from_plus { opened } else { None };
        self.tree.row_menu = match (&origin, opened) {
            (Origin::Row(id), Some(menu)) => Some((menu, id.clone())),
            _ => None,
        };
    }

    /// Whether the menu of the row of `scope` is open.
    pub(crate) fn menu_open_on(&self, scope: &Scope) -> bool {
        let open = self
            .overlays
            .menu
            .as_ref()
            .map(|menu| menu.view.entity_id());
        match (&self.tree.row_menu, scope) {
            (Some((menu, id)), Scope::Container(row)) => open == Some(*menu) && id == row,
            _ => false,
        }
    }

    /// Whether the menu of `+` is open: the button then shows pressed.
    pub(crate) fn plus_menu_open(&self) -> bool {
        let open: Option<EntityId> = self
            .overlays
            .menu
            .as_ref()
            .map(|menu| menu.view.entity_id());
        open.is_some() && open == self.tree.plus_menu
    }

    /// A new `kind` at the place `origin` gives: its row shows with the
    /// name field open. An open name is settled first.
    pub(crate) fn start_naming(
        &mut self,
        kind: Kind,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_naming(true, false, window, cx);
        let Some(preview) = self.session.read(cx).preview(kind, &origin) else {
            return;
        };
        // The new row must show: the filter closes, the containers above it
        // open.
        if self.tree.model.filtering() {
            self.tree.model.clear_filter();
            self.tree.filter = None;
            self.tree._filter_watch = None;
            self.tree.focus_before_filter = None;
        }
        for above in ancestors(preview.outline.items(), &preview.id).unwrap_or_default() {
            if !self.tree.model.is_open(&above) {
                self.tree.model.toggle(&above);
            }
        }
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(first_words(kind), window, cx);
            field
        });
        let watch = cx.subscribe_in(
            &field,
            window,
            |this: &mut MainWindow, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    if let Some(naming) = this.tree.naming.as_mut() {
                        naming.edited = true;
                    }
                }
                InputEvent::PressEnter { .. } => this.end_naming(true, true, window, cx),
                InputEvent::Blur | InputEvent::Focus => {}
            },
        );
        // The field losing the focus to anything else in the window settles
        // the name; another program taking the window's focus does not.
        let handle = field.focus_handle(cx);
        let left = cx.on_focus_out(&handle, window, |this: &mut MainWindow, _, window, cx| {
            if window.is_window_active() {
                this.end_naming(true, false, window, cx);
            }
        });
        field.update(cx, |field, cx| {
            field.select_all(window, cx);
            field.focus(window, cx);
        });
        let new = match kind {
            Kind::Scene => Scope::Scene(preview.id.clone()),
            _ => Scope::Container(preview.id.clone()),
        };
        self.tree.naming = Some(Naming {
            kind,
            origin,
            preview,
            field,
            edited: false,
            _watch: watch,
            _left: left,
        });
        self.tree_changed();
        self.rebuild_tree(cx);
        self.tree.model.set_focus(Some(new.clone()));
        if let Some(entry) = self
            .tree
            .rows
            .iter()
            .position(|row| row.scope == new)
            .and_then(|index| self.tree.entry_of(index))
        {
            self.tree
                .scroll
                .scroll_to_item(entry, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    /// Settles the name being typed and makes the new row: with the typed
    /// name when `typed` and the writer changed it, else the default. With
    /// `refocus`, a new container gives the tree the focus on its row.
    pub(crate) fn end_naming(
        &mut self,
        typed: bool,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(naming) = self.tree.naming.take() else {
            return;
        };
        let name = (typed && naming.edited).then(|| naming.field.read(cx).value().to_string());
        let made = self.session.update(cx, |session, _| {
            session.create(naming.kind, &naming.origin, name.as_deref())
        });
        self.tree_changed();
        match made {
            Ok(created) => {
                self.pages_take_new_scene(cx);
                match created.doc {
                    // Enter opens the new scene and its page takes the
                    // focus; when the name was settled by a click elsewhere,
                    // the click wins and the scene's tab opens behind.
                    Some(_) if refocus => {
                        let scope = Scope::Scene(created.id.clone());
                        self.tree.model.set_focus(Some(scope.clone()));
                        self.open_scope(scope, Opening::Permanent, window, cx);
                    }
                    Some(_) => {
                        let scope = Scope::Scene(created.id.clone());
                        let pane = self.panes.workspace.active_pane();
                        self.change_tabs(crate::panes::Then::Stay, window, cx, |w| {
                            w.open_behind(pane, scope)
                        });
                    }
                    None => {
                        self.tree
                            .model
                            .set_focus(Some(Scope::Container(created.id.clone())));
                        if refocus {
                            self.tree.ring = true;
                            window.focus(&self.dock_focus, cx);
                        }
                    }
                }
            }
            Err(error) => {
                eprintln!("estel: {}", stopped(&error));
                // A scene made and listed but not opened is there to see.
                if !matches!(error, estel_workspace::CreateError::Unopened(_)) {
                    let content = crate::kit::toast::ToastContent {
                        text: shown::couldnt_create(naming.kind, name.as_deref()).into(),
                        links: Vec::new(),
                        offers_undo: false,
                    };
                    self.overlays
                        .toast
                        .update(cx, |toast, cx| toast.show(content, window, cx));
                }
                self.tree.model.set_focus(None);
                // The keys go where Esc on the name sends them: the page.
                if refocus {
                    self.focus_page(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// The window closes with a name open: it is settled as a click
    /// elsewhere would, without moving the focus.
    pub(crate) fn settle_naming_on_close(&mut self, cx: &mut Context<Self>) {
        let Some(naming) = self.tree.naming.take() else {
            return;
        };
        let name = naming
            .edited
            .then(|| naming.field.read(cx).value().to_string());
        let made = self.session.update(cx, |session, _| {
            session.create(naming.kind, &naming.origin, name.as_deref())
        });
        if let Err(error) = made {
            eprintln!("estel: {}", stopped(&error));
        }
    }

    /// Every open page whose tab shows the whole manuscript or a container
    /// takes the scenes its scope now holds, keeping its place and caret.
    pub(crate) fn pages_take_new_scene(&mut self, cx: &mut Context<Self>) {
        let tabs: Vec<_> = self
            .panes
            .workspace
            .panes()
            .iter()
            .flat_map(|pane| pane.tabs().to_vec())
            .filter(|tab| !matches!(tab.scope, Scope::Scene(_)))
            .collect();
        for tab in tabs {
            let docs = self.session.read(cx).docs_of(&tab.scope);
            if let Some(view) = self.panes.view(tab.id).cloned() {
                view.update(cx, |page, cx| page.set_docs(&docs, cx));
            }
        }
    }

    /// The name field in the new row.
    pub(crate) fn name_field(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = self.tree.naming.as_ref()?.field.clone();
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| theme.color(token).rgba();
        let text = crate::kit::field::field("tree-name-text", &field, &theme, cx);
        let accent = colour(Token::AccentPrimary);
        Some(
            div()
                .id(NAME_FIELD)
                .key_context(NAME_CONTEXT)
                .on_action(|_: &StayInNameField, _, _| {})
                .role(Role::Group)
                .aria_label(shown::NAME)
                .relative()
                .flex_1()
                .min_w_0()
                .h(px(FIELD))
                .flex()
                .items_center()
                .px(px(FIELD_PADDING))
                .rounded(px(RADIUS))
                .bg(colour(Token::BgApp))
                .border(px(FIELD_BORDER))
                .border_color(accent)
                .child(
                    div()
                        .id("tree-name-glow")
                        .absolute()
                        .top(px(-(FIELD_BORDER + GLOW)))
                        .left(px(-(FIELD_BORDER + GLOW)))
                        .right(px(-(FIELD_BORDER + GLOW)))
                        .bottom(px(-(FIELD_BORDER + GLOW)))
                        .rounded(px(RADIUS + GLOW))
                        .border(px(GLOW))
                        .border_color(accent)
                        .opacity(GLOW_ALPHA)
                        .test_support(),
                )
                .child(text)
                .capture_key_down(cx.listener(
                    |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        let composing = this
                            .tree
                            .naming
                            .as_ref()
                            .is_some_and(|naming| naming.field.read(cx).is_composing());
                        if composing {
                            return;
                        }
                        match event.keystroke.key.as_str() {
                            // One step: the naming ends with the default name.
                            "escape" => this.end_naming(false, true, window, cx),
                            _ => return,
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    },
                ))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .test_support()
                .into_any_element(),
        )
    }
}

/// What standard error says of a creation that stopped: a new scene that
/// was made but not opened is on disk and in the reading order.
fn stopped(error: &estel_workspace::CreateError) -> String {
    match error {
        estel_workspace::CreateError::Unopened(_) => error.to_string(),
        _ => format!("nothing was made: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use estel_workspace::{CreateError, StoreError};

    #[test]
    fn standard_error_says_a_scene_made_but_not_opened_was_made() {
        let unopened = CreateError::Unopened(StoreError::Outside {
            path: "x.md".into(),
        });
        assert!(!super::stopped(&unopened).contains("nothing was made"));
        assert!(super::stopped(&CreateError::NoPlace).starts_with("nothing was made"));
    }
}
