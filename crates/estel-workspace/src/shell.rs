//! The shell around the page: which regions are shown and how big they are.
//! [`solve_shell_layout`] turns the window's size and the [`ShellState`] into
//! the rectangle of every region. It is pure: the same size and state always
//! give the same rectangles, and the state is never changed by it, so a
//! window made narrower and wide again shows the docks as they were set.
//!
//! Every width and height here includes the region's own 1 px hairline.

/// The height of the title bar.
pub const TITLE_BAR: f32 = 36.0;
/// The width of the activity rail.
pub const RAIL: f32 = 40.0;
/// The status bar's height, with its hairline along the top.
pub const STATUS_BAR: f32 = 24.0;
/// The narrowest a pane may be before two of them stack.
pub const PANE_MIN: f32 = 480.0;

/// The left dock's width when it is first shown or reset, and its limits.
pub const LEFT_DOCK: f32 = 244.0;
pub const LEFT_DOCK_MIN: f32 = 180.0;
pub const LEFT_DOCK_MAX: f32 = 380.0;
/// The right dock's width and limits.
pub const RIGHT_DOCK: f32 = 280.0;
pub const RIGHT_DOCK_MIN: f32 = 240.0;
pub const RIGHT_DOCK_MAX: f32 = 400.0;
/// The bottom dock's height and smallest height; at most this share of the
/// space under the title bar.
pub const BOTTOM_DOCK: f32 = 175.0;
pub const BOTTOM_DOCK_MIN: f32 = 120.0;
pub const BOTTOM_DOCK_SHARE: f32 = 0.45;

/// A rectangle in the window, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
}

/// One dock: whether the writer has it open, and the size they gave it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dock {
    pub open: bool,
    pub size: f32,
}

/// What the writer has set for the shell. The layout reads it and never
/// writes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellState {
    pub left: Dock,
    pub right: Dock,
    pub bottom: Dock,
    /// Two panes instead of one.
    pub split: bool,
    /// The story timeline is hidden and a thin scrollbar takes its place.
    pub timeline_collapsed: bool,
}

impl Default for ShellState {
    /// A new project: the left dock open at its width, the others closed,
    /// one pane.
    fn default() -> Self {
        Self {
            left: Dock {
                open: true,
                size: LEFT_DOCK,
            },
            right: Dock {
                open: false,
                size: RIGHT_DOCK,
            },
            bottom: Dock {
                open: false,
                size: BOTTOM_DOCK,
            },
            split: false,
            timeline_collapsed: false,
        }
    }
}

/// `size` inside `min` and `max`; a size that is not a finite number is
/// `default`.
fn clamp_size(size: f32, min: f32, max: f32, default: f32) -> f32 {
    if size.is_finite() {
        size.clamp(min, max)
    } else {
        default
    }
}

/// `width` inside the left dock's limits. A width that is not a number is
/// the dock's own width.
pub fn clamp_left_width(width: f32) -> f32 {
    clamp_size(width, LEFT_DOCK_MIN, LEFT_DOCK_MAX, LEFT_DOCK)
}

/// How the panes are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Single,
    SideBySide,
    Stacked,
}

/// Where every region is. A dock that is not shown is `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellLayout {
    pub title_bar: Rect,
    pub rail: Rect,
    pub left_dock: Option<Rect>,
    pub right_dock: Option<Rect>,
    pub bottom_dock: Option<Rect>,
    /// One pane, or two: left and right, or top and bottom.
    pub panes: Vec<Rect>,
    pub split: Split,
    /// The status bar along the bottom edge, the whole width of the window;
    /// what stands above it (the toast) measures from its top.
    pub status_bar: Rect,
}

/// The widths of the side docks that leave the centre at least `need`
/// wide: the right dock is hidden first, then the left dock narrows towards
/// its smallest width. When even that is not enough the left dock stays at
/// its smallest width.
fn give_way(space: f32, left: f32, right: f32, need: f32) -> (f32, f32) {
    if space - left - right >= need {
        return (left, right);
    }
    if space - left >= need || left == 0.0 {
        return (left, 0.0);
    }
    (left.min((space - need).max(LEFT_DOCK_MIN)), 0.0)
}

/// The rectangle of every region of a window `width` by `height` showing
/// `state`.
pub fn solve_shell_layout(width: f32, height: f32, state: &ShellState) -> ShellLayout {
    // A size that is not a finite number is an empty window.
    let width = if width.is_finite() {
        width.max(0.0)
    } else {
        0.0
    };
    let height = if height.is_finite() {
        height.max(0.0)
    } else {
        0.0
    };
    let body_top = TITLE_BAR.min(height);
    let status = STATUS_BAR.min(height - body_top);
    let body = height - body_top - status;
    let space = (width - RAIL).max(0.0);
    let left = if state.left.open {
        clamp_left_width(state.left.size)
    } else {
        0.0
    };
    let right = if state.right.open {
        clamp_size(state.right.size, RIGHT_DOCK_MIN, RIGHT_DOCK_MAX, RIGHT_DOCK)
    } else {
        0.0
    };
    let ((left, right), split) = if state.split {
        let (l, r) = give_way(space, left, right, 2.0 * PANE_MIN);
        if space - l - r >= 2.0 * PANE_MIN {
            ((l, r), Split::SideBySide)
        } else {
            (give_way(space, left, right, PANE_MIN), Split::Stacked)
        }
    } else {
        (give_way(space, left, right, PANE_MIN), Split::Single)
    };
    let centre_x = (RAIL + left).min(width);
    let centre_width = (width - right - centre_x).max(0.0);
    let bottom = if state.bottom.open {
        let most = (body * BOTTOM_DOCK_SHARE).max(BOTTOM_DOCK_MIN).min(body);
        clamp_size(
            state.bottom.size,
            BOTTOM_DOCK_MIN.min(most),
            most,
            BOTTOM_DOCK.min(most),
        )
    } else {
        0.0
    };
    let panes_height = body - bottom;
    let centre = Rect::new(centre_x, body_top, centre_width, panes_height);
    let panes = match split {
        Split::Single => vec![centre],
        Split::SideBySide => {
            let first = (centre_width / 2.0).floor();
            vec![
                Rect::new(centre_x, body_top, first, panes_height),
                Rect::new(
                    centre_x + first,
                    body_top,
                    centre_width - first,
                    panes_height,
                ),
            ]
        }
        Split::Stacked => {
            let first = (panes_height / 2.0).floor();
            vec![
                Rect::new(centre_x, body_top, centre_width, first),
                Rect::new(
                    centre_x,
                    body_top + first,
                    centre_width,
                    panes_height - first,
                ),
            ]
        }
    };
    ShellLayout {
        title_bar: Rect::new(0.0, 0.0, width, body_top),
        rail: Rect::new(0.0, body_top, RAIL.min(width), body),
        left_dock: (left > 0.0).then(|| Rect::new(RAIL, body_top, left, body)),
        right_dock: (right > 0.0).then(|| Rect::new(width - right, body_top, right, body)),
        bottom_dock: (bottom > 0.0)
            .then(|| Rect::new(centre_x, body_top + panes_height, centre_width, bottom)),
        panes,
        split,
        status_bar: Rect::new(0.0, height - status, width, status),
    }
}
