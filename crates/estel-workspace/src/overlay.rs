//! What floats over a window, decided in one place: at most one transient
//! surface, nothing floating opened from a floating surface, where the focus
//! goes back when a transient surface closes, and the layer each kind of
//! surface draws in. It draws nothing.

use gpui_kit::FocusHandle;

/// A surface that closes as soon as another one opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transient {
    Menu,
    /// A small panel under a control, such as a picker's field and list.
    Popover,
}

/// A surface that stays until it is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floating {
    /// A dialog or prompt that waits for an answer.
    Dialog,
    /// The Settings window.
    Settings,
    /// The About window.
    About,
    /// Quick Open or the Command Palette: one surface in two modes.
    Palette,
}

/// The layers of a window, from the bottom up, with their stacking value: a
/// higher layer covers a lower one.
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
    /// The stacking value of the layer.
    pub fn z(self) -> u32 {
        self as u32
    }

    /// The paint order a surface of the layer is drawn with, among the
    /// window's deferred surfaces.
    pub fn priority(self) -> usize {
        self.z() as usize * 10
    }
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

    /// Opens a dialog. A transient surface closes first (its number is
    /// returned), so nothing floats on another.
    pub fn open_floating(&mut self, kind: Floating) -> Option<u64> {
        let closed = self.transient.take().map(|(_, id)| id);
        self.give_back = None;
        self.floating = Some(kind);
        closed
    }

    pub fn close_floating(&mut self) {
        self.floating = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_transient_surface_closes_the_one_before() {
        let mut overlays = OverlayController::new();
        let (a, closed) = overlays
            .open_transient(Transient::Menu, false, None)
            .unwrap();
        assert_eq!(closed, None);
        let (b, closed) = overlays
            .open_transient(Transient::Menu, false, None)
            .unwrap();
        assert_eq!(closed, Some(a));
        assert_eq!(overlays.transient(), Some((Transient::Menu, b)));
        assert!(
            overlays.close_transient(a).is_none(),
            "a closed one stays closed"
        );
        overlays.close_transient(b);
        assert_eq!(overlays.transient(), None);
    }

    #[test]
    fn nothing_transient_opens_from_a_floating_surface() {
        let mut overlays = OverlayController::new();
        overlays.open_floating(Floating::Dialog);
        assert_eq!(
            overlays.open_transient(Transient::Menu, overlays.floating().is_some(), None),
            Err(Nested)
        );
        assert_eq!(overlays.transient(), None);
        overlays.close_floating();
        assert!(
            overlays
                .open_transient(Transient::Menu, overlays.floating().is_some(), None)
                .is_ok()
        );
    }

    #[test]
    fn a_floating_surface_closes_the_transient_surface_first() {
        for kind in [
            Floating::Dialog,
            Floating::Settings,
            Floating::About,
            Floating::Palette,
        ] {
            let mut overlays = OverlayController::new();
            let (menu, _) = overlays
                .open_transient(Transient::Menu, false, None)
                .unwrap();
            assert_eq!(overlays.open_floating(kind), Some(menu), "{kind:?}");
            assert_eq!(overlays.transient(), None, "{kind:?}");
            assert_eq!(overlays.floating(), Some(kind), "{kind:?}");
            assert_eq!(
                overlays.open_transient(Transient::Popover, true, None),
                Err(Nested),
                "nothing opens from {kind:?}"
            );
        }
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
        let priorities: Vec<usize> = order.iter().map(|layer| layer.priority()).collect();
        assert!(priorities.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
