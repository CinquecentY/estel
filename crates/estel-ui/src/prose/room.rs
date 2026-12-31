//! What the window tells a page about Zen Mode: whether it is on, whether
//! a key keeps the caret's row in the middle, and how much empty room lies
//! above and below the text so that the page can grow to the window's
//! height without moving a line.

use estel_workspace::shell::Rect;
use gpui_kit::{Bounds, Context, Pixels};

use super::commands::Command;
use super::typography::Typography;
use super::view::ProseView;

impl ProseView {
    /// Where the page stands in the window, as the window last put it.
    pub fn area(&self) -> Option<(f32, f32, f32, f32)> {
        self.area
    }

    /// Zen Mode is on for the window, and with it typewriter centring.
    pub fn set_zen(&mut self, zen: bool, centre: bool) {
        self.tools.zen = zen;
        self.caret.centre = centre;
    }

    /// Whether the page is drawn apart from its pane.
    pub fn set_lifted(&mut self, lifted: bool) {
        self.tools.lifted = lifted;
    }

    /// The page was drawn at `bounds`. While it is in its pane, how far
    /// that is from where the window placed it is kept.
    pub(super) fn record_drawn(&mut self, bounds: Bounds<Pixels>) {
        let Some((left, top, width, height)) = self.area.filter(|_| !self.tools.lifted) else {
            return;
        };
        self.tools.drawn_shift = (
            f32::from(bounds.origin.x) - left,
            f32::from(bounds.origin.y) - top,
            f32::from(bounds.size.width) - width,
            f32::from(bounds.size.height) - height,
        );
    }

    /// Where the page stands in its pane as drawn, `placed` being where
    /// the window places it.
    pub fn drawn(&self, placed: Rect) -> Rect {
        let (x, y, width, height) = self.tools.drawn_shift;
        Rect::new(
            placed.x + x,
            placed.y + y,
            placed.width + width,
            placed.height + height,
        )
    }

    /// Empty room of `above` and `below` pixels round the text, set with
    /// the page's new place. The scroll position is not touched, so when
    /// the window moves the page's top by as much as the room above
    /// changes, no line moves. The room below never gets smaller than the
    /// page is scrolled into, so taking it away moves nothing either: it
    /// goes as the writer scrolls up.
    pub fn set_room(&mut self, above: f32, below: f32) {
        let pad = f64::from(Typography::STANDARD.pane_padding);
        let viewport = f64::from(self.area.map_or(0.0, |area| area.3));
        let (old_top, old_bottom) = self.page.padding();
        let top = pad + f64::from(above);
        let text_end = self.page.total_height() - old_top - old_bottom + top;
        let scroll_top = self.page.scroll_top();
        let scrolled_into = if scroll_top > 0.0 {
            scroll_top + viewport - text_end
        } else {
            0.0
        };
        let bottom = (pad + f64::from(below)).max(scrolled_into);
        if (top, bottom) != (old_top, old_bottom) {
            self.page
                .set_padding_and_viewport(top, bottom, viewport, f64::from(above));
        }
    }

    /// Runs `command` for a press of the pointer: the caret's row is kept
    /// in view as always, never brought to the middle.
    pub fn run_command_by_pointer(&mut self, command: Command, cx: &mut Context<Self>) {
        self.caret.pointer = true;
        self.run_command(command, cx);
        self.caret.pointer = false;
    }
}
