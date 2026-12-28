//! What floats over a window, decided in one place: at most one transient
//! surface (a menu, a popover, a dropdown, a hover card) and at most one
//! floating window; nothing floating opens from another floating surface;
//! each press of `Esc` takes exactly one step, in a fixed order; and the
//! layers stack in a fixed order. It draws nothing and holds the focus to
//! give back when a surface closes.

use gpui_kit::FocusHandle;

/// A surface that closes as soon as another one opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transient {
    Menu,
    Popover,
    Dropdown,
    HoverCard,
}

/// A surface that stays until it is closed: a dialog or a floating window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floating {
    Dialog,
    Window,
}

/// The layers of a window, from the bottom up, with their stacking value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// Docked panes and docks.
    Docked = 0,
    /// Bars that stay at the top of a pane.
    Sticky = 10,
    /// Menus, popovers, dropdowns, hover cards.
    Transient = 20,
    /// The one toast.
    Toast = 30,
    /// Dialogs and floating windows.
    Floating = 40,
    /// Quick Open and the Command Palette.
    Palette = 50,
}

impl Layer {
    /// The stacking value: a higher layer covers a lower one.
    pub fn z(self) -> u32 {
        self as u32
    }
}

/// What one press of `Esc` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscStep {
    /// A marker being edited collapses.
    CollapseMarker,
    /// The open menu or popover closes.
    CloseTransient,
    /// The open dialog or floating window cancels.
    CloseFloating,
    /// The focused toast gives the focus back.
    LeaveToast,
    /// The selection collapses to its head.
    CollapseSelection,
    /// Nothing to do.
    Nothing,
}

/// What the page and the window know when `Esc` is pressed, besides what
/// floats.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EscContext {
    pub marker_editing: bool,
    pub toast_focused: bool,
    pub has_selection: bool,
}

/// A transient surface could not open because it was asked for from a
/// floating surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nested;

/// The open surfaces of one window.
#[derive(Default)]
pub struct OverlayController {
    transient: Option<(Transient, u64)>,
    floating: Option<Floating>,
    next: u64,
    /// Where the focus was before the transient surface took it.
    give_back: Option<FocusHandle>,
}

impl OverlayController {
    pub fn new() -> Self {
        Self::default()
    }

    /// The transient surface that is open, with the number it was opened
    /// under.
    pub fn transient(&self) -> Option<(Transient, u64)> {
        self.transient
    }

    pub fn floating(&self) -> Option<Floating> {
        self.floating
    }

    /// Opens a transient surface of `kind`. One asked for from a floating
    /// surface does not open. Any other transient surface closes first; its
    /// number is returned with the new one. `focus` is where the focus goes
    /// back when this one closes; the one of a surface that was replaced is
    /// kept, since that surface had the focus only for itself.
    pub fn open_transient(
        &mut self,
        kind: Transient,
        from_floating_surface: bool,
        focus: Option<FocusHandle>,
    ) -> Result<(u64, Option<u64>), Nested> {
        if from_floating_surface {
            return Err(Nested);
        }
        let closed = self.transient.take().map(|(_, id)| id);
        if closed.is_none() {
            self.give_back = focus;
        }
        self.next += 1;
        self.transient = Some((kind, self.next));
        Ok((self.next, closed))
    }

    /// Closes the transient surface opened under `id`, if it is still the
    /// open one, and gives the focus to return to.
    pub fn close_transient(&mut self, id: u64) -> Option<FocusHandle> {
        if self.transient.is_some_and(|(_, open)| open == id) {
            self.transient = None;
            return self.give_back.take();
        }
        None
    }

    /// Opens a dialog or floating window. A transient surface closes first
    /// (its number is returned), so nothing floats on another.
    pub fn open_floating(&mut self, kind: Floating) -> Option<u64> {
        let closed = self.transient.take().map(|(_, id)| id);
        self.give_back = None;
        self.floating = Some(kind);
        closed
    }

    pub fn close_floating(&mut self) {
        self.floating = None;
    }

    /// The one step a press of `Esc` takes: a marker being edited first,
    /// then a transient surface, then a floating window, then a focused
    /// toast, then the selection.
    pub fn escape_step(&self, context: EscContext) -> EscStep {
        if context.marker_editing {
            EscStep::CollapseMarker
        } else if self.transient.is_some() {
            EscStep::CloseTransient
        } else if self.floating.is_some() {
            EscStep::CloseFloating
        } else if context.toast_focused {
            EscStep::LeaveToast
        } else if context.has_selection {
            EscStep::CollapseSelection
        } else {
            EscStep::Nothing
        }
    }

    /// The layer a surface draws in.
    pub fn layer_of_transient(_: Transient) -> Layer {
        Layer::Transient
    }

    pub fn layer_of_floating(_: Floating) -> Layer {
        Layer::Floating
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_transient_surface_closes_the_one_before() {
        let mut overlays = OverlayController::new();
        let kinds = [
            Transient::Menu,
            Transient::Popover,
            Transient::Dropdown,
            Transient::HoverCard,
        ];
        for first in kinds {
            for second in kinds {
                let (a, closed) = overlays.open_transient(first, false, None).unwrap();
                let _ = closed;
                let (b, closed) = overlays.open_transient(second, false, None).unwrap();
                assert_eq!(closed, Some(a));
                assert_eq!(overlays.transient(), Some((second, b)));
                assert!(overlays.close_transient(a).is_none());
                overlays.close_transient(b);
                assert_eq!(overlays.transient(), None);
            }
        }
    }

    #[test]
    fn nothing_transient_opens_from_a_floating_surface() {
        let mut overlays = OverlayController::new();
        overlays.open_floating(Floating::Dialog);
        assert_eq!(
            overlays.open_transient(Transient::Menu, true, None),
            Err(Nested)
        );
        assert_eq!(overlays.transient(), None);
    }

    #[test]
    fn a_floating_window_closes_the_transient_surface_first() {
        let mut overlays = OverlayController::new();
        let (menu, _) = overlays
            .open_transient(Transient::Menu, false, None)
            .unwrap();
        assert_eq!(overlays.open_floating(Floating::Window), Some(menu));
        assert_eq!(overlays.transient(), None);
        assert_eq!(overlays.floating(), Some(Floating::Window));
    }

    #[test]
    fn each_escape_takes_exactly_one_step_in_the_fixed_order() {
        let mut overlays = OverlayController::new();
        let all = EscContext {
            marker_editing: true,
            toast_focused: true,
            has_selection: true,
        };
        overlays.open_floating(Floating::Dialog);
        let (menu, _) = overlays
            .open_transient(Transient::Menu, false, None)
            .unwrap();
        assert_eq!(overlays.escape_step(all), EscStep::CollapseMarker);
        let no_marker = EscContext {
            marker_editing: false,
            ..all
        };
        assert_eq!(overlays.escape_step(no_marker), EscStep::CloseTransient);
        overlays.close_transient(menu);
        assert_eq!(overlays.escape_step(no_marker), EscStep::CloseFloating);
        overlays.close_floating();
        assert_eq!(overlays.escape_step(no_marker), EscStep::LeaveToast);
        let selection_only = EscContext {
            toast_focused: false,
            ..no_marker
        };
        assert_eq!(
            overlays.escape_step(selection_only),
            EscStep::CollapseSelection
        );
        assert_eq!(
            overlays.escape_step(EscContext::default()),
            EscStep::Nothing
        );
    }

    #[test]
    fn layers_stack_in_the_fixed_order() {
        let order = [
            Layer::Docked,
            Layer::Sticky,
            Layer::Transient,
            Layer::Toast,
            Layer::Floating,
            Layer::Palette,
        ];
        let values: Vec<u32> = order.iter().map(|layer| layer.z()).collect();
        assert_eq!(values, [0, 10, 20, 30, 40, 50]);
        assert_eq!(
            OverlayController::layer_of_transient(Transient::Menu),
            Layer::Transient
        );
        assert!(
            OverlayController::layer_of_floating(Floating::Dialog)
                > OverlayController::layer_of_transient(Transient::Menu)
        );
    }
}
