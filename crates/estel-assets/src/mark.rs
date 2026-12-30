//! The Estel mark: three stars in a triangle, the top one first.
//!
//! The one drawing of the mark, as outlines in a 100 × 100 box. The program
//! paints these outlines and the icon of the program is made from them, so
//! both always show the same shapes. Small sizes draw each star as three
//! rounded bars; above 32 px each star has six petals and a centre dot.

use std::f32::consts::PI;

/// How the stars are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawing {
    /// Three thick bars per star, shaped for a 16 px mark.
    Bars16,
    /// Three bars per star, shaped for a 32 px mark.
    Bars32,
    /// Six petals and a centre dot per star, for marks above 32 px.
    Petals,
}

/// The drawing for a mark or icon `size` pixels high: the heavy bars up to
/// 24 px, the lighter bars up to 32 px, petals above 32 px.
pub fn drawing_for(size: f32) -> Drawing {
    if size <= 24.0 {
        Drawing::Bars16
    } else if size <= 32.0 {
        Drawing::Bars32
    } else {
        Drawing::Petals
    }
}

/// A point in the 100 × 100 box, y downwards.
pub type Point = (f32, f32);

/// The centres of the three stars, the top star first.
pub fn star_centres(drawing: Drawing) -> [Point; 3] {
    match drawing {
        Drawing::Bars16 => [(50.0, 26.0), (24.0, 73.0), (76.0, 73.0)],
        Drawing::Bars32 => [(50.0, 29.0), (27.0, 70.0), (73.0, 70.0)],
        Drawing::Petals => [(50.0, 31.5), (28.5, 68.5), (71.5, 68.5)],
    }
}

/// One bar: a rectangle with fully rounded ends, `half_length` from its
/// centre to the end of each round cap, `radius` wide on each side, turned
/// `angle` radians from upright.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub centre: Point,
    pub half_length: f32,
    pub radius: f32,
    pub angle: f32,
}

impl Bar {
    /// The two centres of the round caps.
    pub fn ends(&self) -> (Point, Point) {
        let reach = self.half_length - self.radius;
        let (sin, cos) = self.angle.sin_cos();
        // Upright is along -y; a turn is clockwise on screen.
        let (dx, dy) = (-sin * reach, cos * reach);
        let (x, y) = self.centre;
        ((x + dx, y + dy), (x - dx, y - dy))
    }

    /// How far `point` lies outside the bar; negative inside.
    pub fn distance(&self, point: Point) -> f32 {
        let (a, b) = self.ends();
        let (abx, aby) = (b.0 - a.0, b.1 - a.1);
        let (apx, apy) = (point.0 - a.0, point.1 - a.1);
        let length = abx * abx + aby * aby;
        let t = if length == 0.0 {
            0.0
        } else {
            ((apx * abx + apy * aby) / length).clamp(0.0, 1.0)
        };
        let (cx, cy) = (a.0 + abx * t - point.0, a.1 + aby * t - point.1);
        (cx * cx + cy * cy).sqrt() - self.radius
    }
}

/// The three bars of the star at `centre`, at 0°, 60° and 120°.
pub fn star_bars(drawing: Drawing, centre: Point) -> [Bar; 3] {
    let (half_length, radius) = match drawing {
        Drawing::Bars16 => (22.0, 6.0),
        _ => (17.0, 4.0),
    };
    [0.0_f32, 60.0, 120.0].map(|degrees| Bar {
        centre,
        half_length,
        radius,
        angle: degrees * PI / 180.0,
    })
}

/// The radius of the round end of a petal, the half width at its root and
/// how far its round end sits from the star's centre.
const PETAL_TIP: f32 = 2.70;
const PETAL_ROOT: f32 = 0.49;
const PETAL_REACH: f32 = 11.20;
/// The radius of the dot at a petal star's centre.
pub const PETAL_DOT: f32 = 2.03;

/// Points along a closed outline, enough that each curve looks round at the
/// largest size the program draws.
const ARC_STEPS: usize = 12;

/// The outlines that make up the star at `centre`: one polygon per bar or
/// petal, and for petals one more for the centre dot. Points are in the
/// 100 × 100 box.
pub fn star_outlines(drawing: Drawing, centre: Point) -> Vec<Vec<Point>> {
    match drawing {
        Drawing::Bars16 | Drawing::Bars32 => {
            star_bars(drawing, centre).iter().map(bar_outline).collect()
        }
        Drawing::Petals => {
            let mut shapes: Vec<Vec<Point>> = (0..6)
                .map(|petal| petal_outline(centre, petal as f32 * PI / 3.0))
                .collect();
            shapes.push(circle(centre, PETAL_DOT));
            shapes
        }
    }
}

fn bar_outline(bar: &Bar) -> Vec<Point> {
    let (a, b) = bar.ends();
    // `a` is the end turned towards +y before the turn; each cap is a half
    // circle facing away from the other end.
    let mut points = Vec::with_capacity(2 * (ARC_STEPS + 1));
    for (end, start) in [(a, bar.angle), (b, bar.angle + PI)] {
        for step in 0..=ARC_STEPS {
            let theta = start + PI * step as f32 / ARC_STEPS as f32;
            points.push((
                end.0 + bar.radius * theta.cos(),
                end.1 + bar.radius * theta.sin(),
            ));
        }
    }
    points
}

/// One petal pointing up from the centre, then turned: a thin root at the
/// centre widening to a round end.
fn petal_outline(centre: Point, angle: f32) -> Vec<Point> {
    let mut local = vec![(-PETAL_ROOT, 0.0), (-PETAL_TIP, -PETAL_REACH)];
    // The round end: the upper half circle from left to right.
    for step in 1..ARC_STEPS {
        let theta = PI + PI * step as f32 / ARC_STEPS as f32;
        local.push((
            PETAL_TIP * theta.cos(),
            -PETAL_REACH + PETAL_TIP * theta.sin(),
        ));
    }
    local.push((PETAL_TIP, -PETAL_REACH));
    local.push((PETAL_ROOT, 0.0));
    let (sin, cos) = angle.sin_cos();
    local
        .into_iter()
        .map(|(x, y)| (centre.0 + x * cos - y * sin, centre.1 + x * sin + y * cos))
        .collect()
}

fn circle(centre: Point, radius: f32) -> Vec<Point> {
    (0..2 * ARC_STEPS)
        .map(|step| {
            let theta = PI * step as f32 / ARC_STEPS as f32;
            (
                centre.0 + radius * theta.cos(),
                centre.1 + radius * theta.sin(),
            )
        })
        .collect()
}

/// Whether `point` lies inside the closed polygon `outline` (even-odd rule).
pub fn contains(outline: &[Point], point: Point) -> bool {
    let mut inside = false;
    let mut previous = outline[outline.len() - 1];
    for &current in outline {
        let crosses = (current.1 > point.1) != (previous.1 > point.1);
        if crosses {
            let x = previous.0
                + (point.1 - previous.1) * (current.0 - previous.0) / (current.1 - previous.1);
            if point.0 < x {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

/// How much of one pixel the star at `centre` covers, from 0 to 1, in a
/// mark `size` pixels square; `(x, y)` is the pixel's centre in pixels from
/// the mark's top-left corner. Bars are measured by their distance, which
/// gives smooth edges; petals by a grid of samples inside the pixel.
pub fn coverage(drawing: Drawing, centre: Point, size: f32, x: f32, y: f32) -> f32 {
    let scale = size / 100.0;
    match drawing {
        Drawing::Bars16 | Drawing::Bars32 => {
            let point = (x / scale, y / scale);
            let distance = star_bars(drawing, centre)
                .iter()
                .map(|bar| bar.distance(point))
                .fold(f32::MAX, f32::min);
            (0.5 - distance * scale).clamp(0.0, 1.0)
        }
        Drawing::Petals => {
            const GRID: usize = 4;
            let outlines = star_outlines(drawing, centre);
            let mut inside = 0;
            for row in 0..GRID {
                for column in 0..GRID {
                    let sx = x - 0.5 + (column as f32 + 0.5) / GRID as f32;
                    let sy = y - 0.5 + (row as f32 + 0.5) / GRID as f32;
                    let point = (sx / scale, sy / scale);
                    if outlines.iter().any(|outline| contains(outline, point)) {
                        inside += 1;
                    }
                }
            }
            inside as f32 / (GRID * GRID) as f32
        }
    }
}

/// The program's icon in one theme: the mark on a rounded tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    /// The theme's name in settings, such as `slate-dark`.
    pub theme: &'static str,
    pub background: [u8; 3],
    /// A one-pixel edge, where the tile has one.
    pub border: Option<[u8; 3]>,
    pub top_star: [u8; 3],
    pub lower_stars: [u8; 3],
}

/// One tile per theme. The dark tiles take their theme's elevated surface,
/// brand and primary text colours; the Warm Light tile has a parchment ground
/// and darker lower stars of its own, used nowhere else.
pub const TILES: [Tile; 3] = [
    Tile {
        theme: "slate-dark",
        background: [0x1E, 0x22, 0x2B],
        border: Some([0x38, 0x41, 0x52]),
        top_star: [0xD9, 0xA3, 0x5B],
        lower_stars: [0xE4, 0xE7, 0xEE],
    },
    Tile {
        theme: "warm-light",
        background: [0xF4, 0xEE, 0xE3],
        border: None,
        top_star: [0xA8, 0x71, 0x1F],
        lower_stars: [0x3B, 0x32, 0x28],
    },
    Tile {
        theme: "sepia-dark",
        background: [0x28, 0x21, 0x1D],
        border: None,
        top_star: [0xD9, 0xA3, 0x5B],
        lower_stars: [0xE8, 0xDF, 0xD3],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(shapes: &[Vec<Point>]) -> (f32, f32, f32, f32) {
        shapes.iter().flatten().fold(
            (f32::MAX, f32::MAX, f32::MIN, f32::MIN),
            |(l, t, r, b), &(x, y)| (l.min(x), t.min(y), r.max(x), b.max(y)),
        )
    }

    #[test]
    fn small_marks_use_bars_and_large_ones_petals() {
        assert_eq!(drawing_for(16.0), Drawing::Bars16);
        assert_eq!(drawing_for(20.0), Drawing::Bars16);
        assert_eq!(drawing_for(24.0), Drawing::Bars16);
        assert_eq!(drawing_for(24.5), Drawing::Bars32);
        assert_eq!(drawing_for(32.0), Drawing::Bars32);
        assert_eq!(drawing_for(32.5), Drawing::Petals);
        assert_eq!(drawing_for(40.0), Drawing::Petals);
        assert_eq!(drawing_for(256.0), Drawing::Petals);
    }

    #[test]
    fn three_stars_stand_in_a_triangle_with_one_on_top() {
        for drawing in [Drawing::Bars16, Drawing::Bars32, Drawing::Petals] {
            let [top, left, right] = star_centres(drawing);
            assert!(top.1 < left.1 && left.1 == right.1, "{drawing:?}");
            assert!(left.0 < top.0 && top.0 < right.0, "{drawing:?}");
            assert!((top.0 - left.0 - (right.0 - top.0)).abs() < 1e-4);
        }
    }

    #[test]
    fn each_small_star_is_three_bars_and_each_large_star_six_petals_and_a_dot() {
        for drawing in [Drawing::Bars16, Drawing::Bars32] {
            assert_eq!(star_outlines(drawing, (50.0, 50.0)).len(), 3);
        }
        assert_eq!(star_outlines(Drawing::Petals, (50.0, 50.0)).len(), 7);
    }

    #[test]
    fn the_bars_have_the_drawn_sizes() {
        // 12 × 44 with radius 6 at 16 px, 8 × 34 with radius 4 at 32 px.
        let small = star_outlines(Drawing::Bars16, (50.0, 50.0));
        let (l, t, r, b) = bounds(&small[..1]);
        assert!((r - l - 12.0).abs() < 0.01 && (b - t - 44.0).abs() < 0.01);
        let large = star_outlines(Drawing::Bars32, (50.0, 50.0));
        let (l, t, r, b) = bounds(&large[..1]);
        assert!((r - l - 8.0).abs() < 0.01 && (b - t - 34.0).abs() < 0.01);
    }

    #[test]
    fn the_three_stars_never_touch() {
        for drawing in [Drawing::Bars16, Drawing::Bars32, Drawing::Petals] {
            let boxes: Vec<_> = star_centres(drawing)
                .iter()
                .map(|&centre| bounds(&star_outlines(drawing, centre)))
                .collect();
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    let apart = a.2 < b.0 || b.2 < a.0 || a.3 < b.1 || b.3 < a.1;
                    assert!(apart, "{drawing:?}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_bar_outline_and_its_distance_agree() {
        let bar = star_bars(Drawing::Bars16, (50.0, 50.0))[1];
        let outline = bar_outline(&bar);
        for point in [(50.0, 50.0), (60.0, 44.0), (30.0, 30.0), (70.0, 50.0)] {
            assert_eq!(
                contains(&outline, point),
                bar.distance(point) < 0.0,
                "{point:?}"
            );
        }
    }

    #[test]
    fn a_pixel_inside_a_bar_is_covered_and_one_far_away_is_not() {
        let [top, ..] = star_centres(Drawing::Bars16);
        let size = 16.0;
        let (cx, cy) = (top.0 * size / 100.0, top.1 * size / 100.0);
        assert_eq!(coverage(Drawing::Bars16, top, size, cx, cy), 1.0);
        assert_eq!(coverage(Drawing::Bars16, top, size, 0.5, 15.5), 0.0);
        let [top, ..] = star_centres(Drawing::Petals);
        let (cx, cy) = (top.0 * 0.64, top.1 * 0.64);
        assert_eq!(coverage(Drawing::Petals, top, 64.0, cx, cy), 1.0);
    }

    #[test]
    fn everything_fits_the_box() {
        for drawing in [Drawing::Bars16, Drawing::Bars32, Drawing::Petals] {
            let shapes: Vec<_> = star_centres(drawing)
                .iter()
                .flat_map(|&centre| star_outlines(drawing, centre))
                .collect();
            let (l, t, r, b) = bounds(&shapes);
            assert!(
                l >= 0.0 && t >= 0.0 && r <= 100.0 && b <= 100.0,
                "{drawing:?}"
            );
        }
    }
}
