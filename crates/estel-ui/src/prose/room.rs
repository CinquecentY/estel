//! What the window tells a page about Zen Mode: whether it is on, whether
//! a key keeps the caret's row in the middle, and how much empty room lies
//! above and below the text so that the page can grow to the window's
//! height without moving a line.

use gpui_kit::Context;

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
            self.page.set_padding_and_viewport(top, bottom, viewport);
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
