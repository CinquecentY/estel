//! The Estel mark as the program draws it: the shared outlines of
//! `estel_assets::mark`, the top star in `--brand` and the lower two in
//! `--text-primary`.

use estel_assets::mark::{Point, drawing_for, star_centres, star_outlines};
use gpui_kit::{IntoElement, PathBuilder, Styled, canvas, point, px};

use crate::theme::{Theme, Token};

/// The shapes of a mark `size` pixels square, in pixels from its top-left
/// corner, each with the token it is painted in. The top star comes first.
pub fn shapes(size: f32) -> Vec<(Vec<Point>, Token)> {
    let drawing = drawing_for(size);
    let scale = size / 100.0;
    star_centres(drawing)
        .iter()
        .enumerate()
        .flat_map(|(star, &centre)| {
            let token = if star == 0 {
                Token::Brand
            } else {
                Token::TextPrimary
            };
            star_outlines(drawing, centre)
                .into_iter()
                .map(move |outline| {
                    let scaled = outline
                        .into_iter()
                        .map(|(x, y)| (x * scale, y * scale))
                        .collect();
                    (scaled, token)
                })
        })
        .collect()
}

/// The mark, `size` pixels square, in the colours of `theme`.
pub fn mark(size: f32, theme: &Theme) -> impl IntoElement + use<> {
    let painted: Vec<_> = shapes(size)
        .into_iter()
        .map(|(outline, token)| (outline, theme.color(token).rgba()))
        .collect();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for (outline, color) in &painted {
                let mut path = PathBuilder::fill();
                let at = |(x, y): Point| bounds.origin + point(px(x), px(y));
                path.move_to(at(outline[0]));
                for &corner in &outline[1..] {
                    path.line_to(at(corner));
                }
                path.close();
                // An outline that cannot be built is skipped; the others
                // still draw.
                if let Ok(path) = path.build() {
                    window.paint_path(path, *color);
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_star_is_the_brand_colour_and_the_lower_two_the_text_colour() {
        let shapes = shapes(16.0);
        assert_eq!(shapes.len(), 9, "three stars of three bars");
        assert!(shapes[..3].iter().all(|(_, token)| *token == Token::Brand));
        assert!(
            shapes[3..]
                .iter()
                .all(|(_, token)| *token == Token::TextPrimary)
        );
    }

    /// The colour of the pixel of highest coverage in each star of a 16 px
    /// mark drawn on the bar at `scale`, worked out from the shared outline.
    fn densest_pixels(theme: &Theme, scale: f32) -> Vec<([f32; 3], [f32; 3], [f32; 3])> {
        use estel_assets::mark::coverage;
        let channels = |token: Token| {
            let c = theme.color(token);
            [f32::from(c.red), f32::from(c.green), f32::from(c.blue)]
        };
        let background = channels(Token::BgApp);
        let drawing = drawing_for(16.0);
        let side = 16.0 * scale;
        star_centres(drawing)
            .iter()
            .enumerate()
            .map(|(star, &centre)| {
                let token = if star == 0 {
                    Token::Brand
                } else {
                    Token::TextPrimary
                };
                let mut best = 0.0_f32;
                for row in 0..side.ceil() as u32 {
                    for column in 0..side.ceil() as u32 {
                        let x = column as f32 + 0.5;
                        let y = row as f32 + 0.5;
                        best = best.max(coverage(drawing, centre, side, x, y));
                    }
                }
                let ink = channels(token);
                let pixel: Vec<f32> = (0..3)
                    .map(|c| background[c] * (1.0 - best) + ink[c] * best)
                    .collect();
                ([pixel[0], pixel[1], pixel[2]], ink, background)
            })
            .collect()
    }

    #[test]
    fn a_pixel_check_finds_the_brand_on_top_and_the_text_colour_below_in_every_theme() {
        for name in crate::theme::ThemeName::ALL {
            let theme = Theme::new(name);
            for (pixel, ink, _) in densest_pixels(&theme, 2.0) {
                for c in 0..3 {
                    assert!(
                        (pixel[c] - ink[c]).abs() <= 1.0,
                        "{name:?} at 200 %: {pixel:?} {ink:?}"
                    );
                }
            }
            for scale in [1.0, 1.25] {
                for (pixel, ink, background) in densest_pixels(&theme, scale) {
                    for c in 0..3 {
                        let span = ink[c] - background[c];
                        if span.abs() < 1.0 {
                            continue;
                        }
                        let share = (pixel[c] - background[c]) / span;
                        assert!(share >= 0.7, "{name:?} at {scale}: {pixel:?} {ink:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_shapes_fill_the_size_they_are_drawn_at() {
        for size in [16.0, 32.0, 40.0] {
            let all: Vec<_> = shapes(size).into_iter().flat_map(|(o, _)| o).collect();
            assert!(
                all.iter()
                    .all(|&(x, y)| (0.0..=size).contains(&x) && (0.0..=size).contains(&y))
            );
        }
        assert_eq!(
            shapes(40.0).len(),
            21,
            "three stars of six petals and a dot"
        );
    }
}
