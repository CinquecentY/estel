//! The story timeline beside each page, and the thin scrollbar that takes
//! its place while it is hidden. The rail takes its presses itself: a press
//! jumps or grabs the thumb, and the thumb follows the pointer until the
//! button is let go, wherever the pointer goes.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::{
    AnyElement, App, Context, DispatchPhase, Entity, HitboxBehavior, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Role,
    ScrollEvent, StatefulInteractiveElement, Styled, TestSupportExt, Window, canvas, div, fill,
    point, prelude::*, px, size,
};

use crate::MainWindow;
use crate::kit::menu::{Area, MenuEntry, MenuItem, MenuSpec};
use crate::prose::timeline::{
    self, PIP_HEIGHT, PIP_WIDTH, THUMB_ALPHA, THUMB_INSET, TICK_LONG, TICK_SHORT, TIMELINE,
};
use crate::prose::view::ProseView;
use crate::shown_text as shown;
use crate::tab_strip::numbered;
use crate::theme::{ActiveTheme, Token, tinted};

/// The width of the menus of the rail and of the thin scrollbar.
const MENU_WIDTH: f32 = 200.0;
/// The thin scrollbar: its thumb's width, the room beside it and the band
/// along the page's edge that takes its right-click.
const BAR_THUMB: f32 = 4.0;
const BAR_INSET: f32 = 2.0;
const BAR_BAND: f32 = 12.0;

impl MainWindow {
    /// What stands at the right edge of the page `view` in pane `pane`: the
    /// story timeline, or the thin scrollbar laid over the page.
    pub(crate) fn page_edge(
        &mut self,
        pane: usize,
        page: estel_workspace::shell::Rect,
        view: &Entity<ProseView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.shell.timeline_collapsed {
            self.thin_scrollbar(pane, page, view, cx)
        } else {
            self.timeline(pane, page, view, cx)
        }
    }

    /// Moves each page to where its thin scrollbar put it since the last
    /// frame.
    pub(crate) fn follow_scrollbars(&mut self, cx: &mut App) {
        for pane in 0..2 {
            if let Some(top) = self.page_scroll[pane].take_wanted()
                && let Some(view) = self.panes.shown(pane).cloned()
            {
                view.update(cx, |view, cx| view.scroll_to(top, cx));
            }
        }
    }

    fn timeline(
        &mut self,
        pane: usize,
        page: estel_workspace::shell::Rect,
        view: &Entity<ProseView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| Hsla::from(theme.color(token).rgba());
        let rail = page.height;
        let marks = {
            let session = self.session.read(cx);
            let prose = view.read(cx);
            self.timelines[pane].marks(prose, session, rail)
        };
        let state = view.read(cx).page();
        let (total, seen, top) = (
            state.total_height(),
            state.viewport_height(),
            state.scroll_top(),
        );
        let (thumb_top, thumb_height) = timeline::thumb(total, seen, top, rail);
        let tick = colour(Token::BorderStrong);
        let pips = [colour(Token::MarkerTodo), colour(Token::MarkerRetcon)];
        let thumb_colour = tinted(colour(Token::TextMuted), THUMB_ALPHA);
        let grab = self.rail_grab[pane].clone();
        let page_view = view.clone();
        let main = cx.entity().downgrade();
        let painter = canvas(
            // What is drawn over the rail, a menu or a panel, takes its own
            // presses: the rail answers only where its hitbox is the one hit.
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let origin = bounds.origin;
                let at = |x: f32, y: f32, w: f32, h: f32| {
                    gpui_kit::Bounds::new(origin + point(px(x), px(y)), size(px(w), px(h)))
                };
                // The thumb goes under the marks, so a tick or a pip shows in
                // its token's colour at full strength wherever the thumb is.
                window.paint_quad(fill(
                    at(
                        THUMB_INSET,
                        thumb_top,
                        TIMELINE - 1.0 - 2.0 * THUMB_INSET,
                        thumb_height,
                    ),
                    thumb_colour,
                ));
                for &(row, long) in &marks.ticks {
                    let length = if long { TICK_LONG } else { TICK_SHORT };
                    window.paint_quad(fill(at(TIMELINE - 1.0 - length, row, length, 1.0), tick));
                }
                for &(row, kind) in &marks.pips {
                    let ink = pips[kind.min(pips.len() - 1)];
                    window.paint_quad(fill(
                        at(
                            (TIMELINE - 1.0 - PIP_WIDTH) / 2.0,
                            row,
                            PIP_WIDTH,
                            PIP_HEIGHT,
                        ),
                        ink,
                    ));
                }
                let local = move |y: gpui_kit::Pixels| f32::from(y - origin.y);
                let jump = {
                    let page = page_view.clone();
                    move |thumb_at: f32, cx: &mut App| {
                        let top = timeline::top_for(thumb_at, total, seen, rail);
                        page.update(cx, |page, cx| page.scroll_to(top, cx));
                    }
                };
                window.on_mouse_event({
                    let (grab, jump, main) = (grab.clone(), jump.clone(), main.clone());
                    let hitbox = hitbox.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || !hitbox.is_hovered_at(event.position, window)
                        {
                            return;
                        }
                        let y = local(event.position.y);
                        match event.button {
                            MouseButton::Left => {
                                // A press on the thumb holds it where it was
                                // taken; anywhere else the thumb centres there.
                                let held = if (thumb_top..thumb_top + thumb_height).contains(&y) {
                                    y - thumb_top
                                } else {
                                    jump(y - thumb_height / 2.0, cx);
                                    thumb_height / 2.0
                                };
                                grab.set(Some(held));
                            }
                            MouseButton::Right => {
                                let anchor = Area {
                                    x: f32::from(event.position.x),
                                    y: f32::from(event.position.y),
                                    width: 0.0,
                                    height: 0.0,
                                };
                                let _ = main.update(cx, |main, cx| {
                                    main.open_edge_menu(false, anchor, window, cx);
                                });
                            }
                            _ => return,
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event({
                    let (grab, jump) = (grab.clone(), jump.clone());
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        match (grab.get(), event.pressed_button) {
                            (Some(held), Some(MouseButton::Left)) => {
                                jump(local(event.position.y) - held, cx);
                                cx.stop_propagation();
                            }
                            (Some(_), _) => grab.set(None),
                            _ => {}
                        }
                    }
                });
                window.on_mouse_event({
                    let grab = grab.clone();
                    move |event: &MouseUpEvent, phase, _, _| {
                        if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                            grab.set(None);
                        }
                    }
                });
                window.on_mouse_event({
                    let page = page_view.clone();
                    move |event: &ScrollEvent, phase, window, cx| {
                        if phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window) {
                            page.update(cx, |page, cx| {
                                page.scroll(event.delta);
                                cx.notify();
                            });
                            cx.stop_propagation();
                        }
                    }
                });
            },
        )
        .size_full();
        div()
            .id(numbered("story-timeline", pane))
            .role(Role::ScrollBar)
            .aria_label(shown::STORY_TIMELINE)
            .aria_value(format!("{thumb_top:.0} {thumb_height:.0}"))
            .flex_none()
            .w(px(TIMELINE))
            .h_full()
            .border_l_1()
            .border_color(colour(Token::BorderSubtle))
            .bg(colour(Token::BgCanvas))
            .child(painter)
            .test_support()
            .into_any_element()
    }

    fn thin_scrollbar(
        &mut self,
        pane: usize,
        page: estel_workspace::shell::Rect,
        view: &Entity<ProseView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<ActiveTheme>().0;
        let colour = |token| Hsla::from(theme.color(token).rgba());
        let state = view.read(cx).page();
        let bounds = gpui_kit::Bounds::new(
            point(px(page.x), px(page.y)),
            size(px(page.width), px(page.height)),
        );
        // A page that fits its view has nothing to scroll and no bar.
        let scrolls = state.total_height() > state.viewport_height();
        let handle = self.page_scroll[pane].clone();
        handle.sync(bounds, state.scroll_top(), state.total_height());
        let thumb = tinted(colour(Token::TextMuted), THUMB_ALPHA * 2.0);
        let bar = Scrollbar::vertical(&handle)
            .id(numbered("page-scrollbar", pane))
            .mode(ScrollbarMode::Always)
            .viewport_bounds(bounds)
            .styles(|styles| {
                styles
                    .track(|track| track.bg(tinted(colour(Token::BgCanvas), 0.0)))
                    .thumb(|t| t.bg(thumb).width(px(BAR_THUMB)).inset(px(BAR_INSET)))
                    .thumb_hover(|t| t.bg(thumb).width(px(BAR_THUMB)).inset(px(BAR_INSET)))
                    .thumb_active(|t| t.bg(thumb).width(px(BAR_THUMB)).inset(px(BAR_INSET)))
            });
        let band = div()
            .id(numbered("page-scrollbar-band", pane))
            .role(Role::ScrollBar)
            .aria_label(shown::SHOW_TIMELINE)
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .w(px(BAR_BAND))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let anchor = Area {
                        x: f32::from(event.position.x),
                        y: f32::from(event.position.y),
                        width: 0.0,
                        height: 0.0,
                    };
                    this.open_edge_menu(true, anchor, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }),
            )
            .test_support();
        div()
            .absolute()
            .inset_0()
            .when(scrolls, |edge| edge.child(bar))
            .child(band)
            .into_any_element()
    }

    /// The menu of the rail (`Hide Story Timeline`) or, with `show`, of the
    /// thin scrollbar (`Show Story Timeline`).
    fn open_edge_menu(
        &mut self,
        show: bool,
        anchor: Area,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let main = cx.entity().downgrade();
        let label = if show {
            shown::SHOW_TIMELINE
        } else {
            shown::HIDE_TIMELINE
        };
        // The menu's rows run while the window is busy with the menu, so the
        // change waits for that to end.
        let action = Rc::new(move |_: &mut Window, cx: &mut App| {
            let main = main.clone();
            cx.defer(move |cx| {
                let _ = main.update(cx, |main, cx| main.set_timeline_collapsed(!show, cx));
            });
        });
        let menu = MenuSpec {
            name: shown::STORY_TIMELINE.into(),
            entries: vec![MenuEntry::Item(MenuItem {
                icon: None,
                label: label.into(),
                shortcut: None,
                hint: None,
                action,
                muted: false,
            })],
            width: MENU_WIDTH,
            icon: crate::kit::menu::ICON,
        };
        self.open_menu(menu, anchor, false, window, cx);
    }

    /// Hides or shows the story timeline of every page of the window, and
    /// keeps the choice with the project.
    pub(crate) fn set_timeline_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        if self.shell.timeline_collapsed != collapsed {
            self.shell.timeline_collapsed = collapsed;
            self.write_tabs(cx);
            cx.notify();
        }
    }
}

/// Where the thumb of a pane's rail is held, from its top, while it is
/// dragged.
pub type RailGrab = Rc<Cell<Option<f32>>>;
