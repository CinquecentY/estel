//! A menu opened from a button hangs off the button's edge, above it when
//! there is no room below, and never covers the button: for every menu
//! opened from a button, at each edge of the window and in a window too
//! short for the menu on either side.

use estel_ui::kit::menu::{Area, WINDOW_MARGIN, place_menu};

type Rect = (f32, f32, f32, f32);

/// How a menu's opener turns its button into the anchor it hands over.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// The button itself.
    Button,
    /// From the button down to the title bar's lower edge.
    ToBarBottom,
    /// The button and its focus ring with the tooltip's distance round it.
    Ringed,
    /// The button's line grown by the block menu's gap above and below.
    Line,
}

fn anchor(button: Rect, shape: Shape) -> Area {
    let (x, y, width, height) = button;
    let (top, bottom) = match shape {
        Shape::Button => (y, y + height),
        Shape::ToBarBottom => (y, y.max(36.0)),
        Shape::Ringed => (y - 7.0, y + height + 7.0),
        Shape::Line => (y - 2.0 - 6.0, y + height + 2.0 + 6.0),
    };
    let grow = if matches!(shape, Shape::Ringed) {
        7.0
    } else {
        0.0
    };
    Area {
        x: x - grow,
        y: top,
        width: width + 2.0 * grow,
        height: bottom - top,
    }
}

fn meet(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Every menu opened from a button, with its button's size, how it
/// anchors and the menu's size: heights at least those of the longest
/// menu each can show (rows of 28, separators of 9, 10 of frame).
/// A menu: its name, its button's size, how it anchors, its size.
type Menu = (&'static str, (f32, f32), Shape, (f32, f32));

const MENUS: [Menu; 7] = [
    ("block menu", (24.0, 24.0), Shape::Line, (248.0, 206.0)),
    ("··· menu", (24.0, 24.0), Shape::Button, (300.0, 220.0)),
    (
        "Estel menu",
        (70.0, 28.0),
        Shape::ToBarBottom,
        (272.0, 260.0),
    ),
    (
        "story menu",
        (120.0, 28.0),
        Shape::ToBarBottom,
        (272.0, 200.0),
    ),
    (
        "style dropdown",
        (104.0, 22.0),
        Shape::Button,
        (180.0, 200.0),
    ),
    ("entry menu", (96.0, 144.0), Shape::Ringed, (220.0, 220.0)),
    ("header +", (20.0, 20.0), Shape::Button, (200.0, 100.0)),
];

/// In the smallest window the program allows, every menu fits whole on
/// one side of its button wherever the button stands.
#[test]
fn in_the_smallest_window_every_menu_fits_whole_beside_its_button() {
    let window = (1024.0, 680.0);
    let mut faults = Vec::new();
    for (name, (w, h), shape, size) in MENUS {
        let lowest = match shape {
            Shape::ToBarBottom => 4.0,
            _ => window.1 - h,
        };
        let mut y = 0.0;
        while y <= lowest {
            let button = (400.0, y, w, h);
            let area = anchor(button, shape);
            let placed = place_menu(area, size, window);
            let menu = (placed.x, placed.y, size.0, size.1);
            let inside = placed.y >= 0.0 && placed.y + size.1 <= window.1;
            if meet(menu, button) || !inside {
                faults.push(format!("{name}: button at {y}: menu {menu:?}"));
                break;
            }
            y += 1.0;
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_menu_from_a_button_never_covers_the_button_at_any_edge_of_the_window() {
    let wide = (1440.0, 900.0);
    let mut faults = Vec::new();
    for (name, (w, h), shape, size) in MENUS {
        // (where, the button's place, the window)
        let mut places = vec![
            ("top left", (0.0, 4.0), wide),
            ("top right", (wide.0 - w, 4.0), wide),
            ("bottom left", (0.0, wide.1 - h - 2.0), wide),
            ("bottom right", (wide.0 - w, wide.1 - h - 2.0), wide),
            ("left middle", (0.0, (wide.1 - h) / 2.0), wide),
            ("right middle", (wide.0 - w, (wide.1 - h) / 2.0), wide),
        ];
        // Too short for the menu either side of a button in the middle.
        let short = (1440.0, size.1 + h);
        places.push(("short window", (600.0, (short.1 - h) / 2.0), short));
        for (place, (x, y), window) in places {
            if matches!(shape, Shape::ToBarBottom) && place != "top left" && place != "top right" {
                continue;
            }
            let button = (x, y, w, h);
            let area = anchor(button, shape);
            let placed = place_menu(area, size, window);
            let menu = (placed.x, placed.y, size.0, size.1);
            if meet(menu, button) {
                faults.push(format!("{name}, {place}: {menu:?} covers {button:?}"));
            }
            let edge = if placed.above {
                placed.y + size.1 - area.y
            } else {
                placed.y - (area.y + area.height)
            };
            let fits_below = area.y + area.height + size.1 <= window.1 - WINDOW_MARGIN;
            if fits_below && (placed.above || edge.abs() > 0.01) {
                faults.push(format!(
                    "{name}, {place}: not hung under the button {menu:?}"
                ));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
