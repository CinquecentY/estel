//! Where the window opens: the place `config.yaml` kept, on the displays
//! there are now.

use estel_io::config::{self, Rect, WindowPlace};
use gpui_kit::{App, Bounds, Pixels, WindowBounds, point, px, size};

use crate::ConfigFile;

/// The visible area of each present display, and of the primary one.
fn display_areas(cx: &App) -> (Vec<Rect>, Option<Rect>) {
    let rect = |bounds: Bounds<gpui_kit::Pixels>| Rect {
        x: f32::from(bounds.origin.x),
        y: f32::from(bounds.origin.y),
        width: f32::from(bounds.size.width),
        height: f32::from(bounds.size.height),
    };
    let all = cx
        .displays()
        .iter()
        .map(|display| rect(display.visible_bounds()))
        .collect();
    let primary = cx
        .primary_display()
        .map(|display| rect(display.visible_bounds()));
    (all, primary)
}

/// Where the window opens, from what `config` kept, on the displays there
/// are now.
pub(crate) fn opening_bounds(config: &ConfigFile, cx: &App) -> Option<WindowBounds> {
    let (displays, primary) = display_areas(cx);
    let primary = primary.or_else(|| displays.first().copied())?;
    let saved = config.window();
    let rect = config::place_on(saved, &displays, primary);
    let bounds = Bounds::new(
        point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    );
    Some(
        if saved.is_some_and(|place| place.maximized && place.is_real()) {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        },
    )
}

/// How far right and down of the window it was opened from a new window
/// opens.
pub(crate) const NEXT_TO: f32 = 24.0;

/// Where a window opened from a window at `bounds` opens: `NEXT_TO` right
/// of and below it, at its size, kept on the displays there are now; never
/// maximised.
pub(crate) fn next_to(bounds: Bounds<Pixels>, cx: &App) -> Option<WindowBounds> {
    let (displays, primary) = display_areas(cx);
    let primary = primary.or_else(|| displays.first().copied())?;
    let place = WindowPlace::new(
        f32::from(bounds.origin.x) + NEXT_TO,
        f32::from(bounds.origin.y) + NEXT_TO,
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
        false,
    );
    let rect = config::place_on(Some(&place), &displays, primary);
    Some(WindowBounds::Windowed(Bounds::new(
        point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    )))
}
