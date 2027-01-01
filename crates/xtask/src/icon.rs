//! The icon of the program: the mark on its tile. The Windows icon is the
//! Slate Dark tile at every size Windows asks for, written as one `.ico` file;
//! each theme's tile is also written as a large PNG.
//!
//! The same input always gives the same bytes: nothing random, no clock, no
//! compression.

use std::path::Path;

use estel_assets::mark::{Drawing, TILES, Tile, coverage, drawing_for, star_centres};

use crate::png;

/// The sizes in the file, in pixels.
pub const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

/// The size of each theme's PNG tile, in pixels.
pub const TILE_SIZE: u32 = 256;

/// The tile of the Windows icon.
const WINDOWS_TILE: &Tile = &TILES[0];

/// The tile's corner radius as a share of its side.
const CORNER: f32 = 0.25;

/// The drawing of the stars on an icon `side` pixels square: the mark's own
/// rule, by the size of the icon.
pub fn drawing(side: u32) -> Drawing {
    drawing_for(side as f32)
}

/// How large the mark is on a tile of `side` pixels: almost the whole tile
/// at the smallest sizes, three quarters of it at the largest.
fn mark_size(side: f32) -> f32 {
    if side <= 20.0 {
        side * 15.0 / 16.0
    } else if side <= 40.0 {
        side * 28.0 / 32.0
    } else {
        side * 0.75
    }
}

/// How far the pixel centre `(x, y)` lies outside a square of `side` pixels
/// with rounded corners of `radius`, shrunk by `inset` on every side.
fn rounded_square_distance(side: f32, radius: f32, inset: f32, x: f32, y: f32) -> f32 {
    let half = side / 2.0 - inset;
    let radius = (radius - inset).max(0.0);
    let (qx, qy) = (
        (x - side / 2.0).abs() - (half - radius),
        (y - side / 2.0).abs() - (half - radius),
    );
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

/// Paints `colour` with coverage `alpha` over `pixel` (straight alpha).
fn over(pixel: &mut [f32; 4], colour: [u8; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let out = alpha + pixel[3] * (1.0 - alpha);
    for channel in 0..3 {
        let source = f32::from(colour[channel]);
        pixel[channel] = (source * alpha + pixel[channel] * pixel[3] * (1.0 - alpha)) / out;
    }
    pixel[3] = out;
}

/// `tile` at `side` pixels, as rows of RGBA from the top.
pub fn render(tile: &Tile, side: u32) -> Vec<[u8; 4]> {
    render_with(tile, side, drawing(side))
}

/// `tile` at `side` pixels with its stars in `drawing`.
fn render_with(tile: &Tile, side: u32, drawing: Drawing) -> Vec<[u8; 4]> {
    let side_f = side as f32;
    let radius = side_f * CORNER;
    let border = (side_f / 96.0).max(1.0);
    let mark = mark_size(side_f);
    let offset = (side_f - mark) / 2.0;
    let centres = star_centres(drawing);
    let cover = |distance: f32| (0.5 - distance).clamp(0.0, 1.0);
    let mut pixels = Vec::with_capacity((side * side) as usize);
    for row in 0..side {
        for column in 0..side {
            let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
            let mut pixel = [0.0_f32; 4];
            let inset = match tile.border {
                Some(edge) => {
                    over(
                        &mut pixel,
                        edge,
                        cover(rounded_square_distance(side_f, radius, 0.0, x, y)),
                    );
                    border
                }
                None => 0.0,
            };
            over(
                &mut pixel,
                tile.background,
                cover(rounded_square_distance(side_f, radius, inset, x, y)),
            );
            for (star, &centre) in centres.iter().enumerate() {
                let colour = if star == 0 {
                    tile.top_star
                } else {
                    tile.lower_stars
                };
                let alpha = coverage(drawing, centre, mark, x - offset, y - offset);
                over(&mut pixel, colour, alpha);
            }
            pixels.push(pixel.map(|channel| channel.round().clamp(0.0, 255.0) as u8));
            let last = pixels.last_mut().expect("just pushed");
            last[3] = (pixel[3] * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    pixels
}

/// One image of the icon as Windows reads it: a bitmap header, the pixels
/// bottom row first in blue, green, red, alpha, and a mask that hides
/// nothing (the alpha decides).
fn bitmap(side: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    let mask_row = side.div_ceil(32) * 4;
    let mut out = Vec::new();
    out.extend_from_slice(&40_u32.to_le_bytes());
    out.extend_from_slice(&(side as i32).to_le_bytes());
    out.extend_from_slice(&(2 * side as i32).to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&32_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&(side * side * 4 + mask_row * side).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for row in (0..side).rev() {
        for column in 0..side {
            let [r, g, b, a] = pixels[(row * side + column) as usize];
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    out.resize(out.len() + (mask_row * side) as usize, 0);
    out
}

/// The whole `.ico` file with every size.
pub fn ico() -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = SIZES
        .iter()
        .map(|&side| (side, bitmap(side, &render(WINDOWS_TILE, side))))
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (side, data) in &images {
        // 256 is written as 0.
        let byte = if *side >= 256 { 0 } else { *side as u8 };
        out.extend_from_slice(&[byte, byte, 0, 0]);
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&32_u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        out.extend_from_slice(&data);
    }
    out
}

/// `tile` as a PNG file of `TILE_SIZE` pixels.
pub fn tile_png(tile: &Tile) -> Vec<u8> {
    png::encode(TILE_SIZE, &render(tile, TILE_SIZE))
}

/// Writes the Windows icon to `ico_path`, and each theme's tile into
/// `tile_folder` as `<theme>.png`. Returns the bytes written.
pub fn write(ico_path: &Path, tile_folder: &Path) -> std::io::Result<usize> {
    let bytes = ico();
    std::fs::write(ico_path, &bytes)?;
    let mut total = bytes.len();
    std::fs::create_dir_all(tile_folder)?;
    for tile in &TILES {
        let png = tile_png(tile);
        std::fs::write(tile_folder.join(format!("{}.png", tile.theme)), &png)?;
        total += png.len();
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(side: u32, x: u32, y: u32) -> [u8; 4] {
        render(WINDOWS_TILE, side)[(y * side + x) as usize]
    }

    #[test]
    fn the_file_holds_every_size_in_order() {
        let bytes = ico();
        assert_eq!(&bytes[..6], &[0, 0, 1, 0, 8, 0]);
        for (index, side) in SIZES.iter().enumerate() {
            let entry = &bytes[6 + 16 * index..6 + 16 * (index + 1)];
            let expected = if *side == 256 { 0 } else { *side as u8 };
            assert_eq!((entry[0], entry[1]), (expected, expected));
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let header = &bytes[offset..offset + 8];
            assert_eq!(u32::from_le_bytes(header[..4].try_into().unwrap()), 40);
            assert_eq!(
                i32::from_le_bytes(header[4..8].try_into().unwrap()),
                *side as i32
            );
        }
    }

    #[test]
    fn two_runs_give_the_same_bytes() {
        assert_eq!(ico(), ico());
    }

    #[test]
    fn the_committed_icon_is_what_the_command_makes() {
        let committed = std::fs::read(super::super::icon_path()).expect("the committed icon");
        assert!(
            committed == ico(),
            "run `cargo xtask build-icon` and commit the result"
        );
    }

    #[test]
    fn each_size_draws_its_stars_as_the_table_says() {
        let expected = [
            Drawing::Bars16,
            Drawing::Bars16,
            Drawing::Bars16,
            Drawing::Bars32,
            Drawing::Petals,
            Drawing::Petals,
            Drawing::Petals,
            Drawing::Petals,
        ];
        let all = [Drawing::Bars16, Drawing::Bars32, Drawing::Petals];
        for (side, want) in SIZES.into_iter().zip(expected) {
            assert_eq!(drawing(side), want, "{side}");
            let drawn = render(WINDOWS_TILE, side);
            assert!(
                drawn == render_with(WINDOWS_TILE, side, want),
                "{side} is drawn with {want:?}"
            );
            for other in all.into_iter().filter(|d| *d != want) {
                assert!(
                    drawn != render_with(WINDOWS_TILE, side, other),
                    "{side} is not drawn with {other:?}"
                );
            }
        }
    }

    #[test]
    fn the_top_star_is_amber_and_the_lower_ones_ink_on_the_slate_tile() {
        for side in SIZES {
            let s = side as f32;
            let mark = mark_size(s);
            let offset = (s - mark) / 2.0;
            let [top, left, right] = star_centres(drawing(side));
            let drawn = render(WINDOWS_TILE, side);
            // The pixel the star covers most, near its centre.
            let at = |centre: (f32, f32)| {
                let (cx, cy) = (
                    offset + centre.0 * mark / 100.0,
                    offset + centre.1 * mark / 100.0,
                );
                let reach = (mark / 10.0).ceil() as i64;
                let mut best = (0.0_f32, [0_u8; 4]);
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (x, y) = (cx as i64 + dx, cy as i64 + dy);
                        let (px, py) = (x as f32 + 0.5 - offset, y as f32 + 0.5 - offset);
                        let cover = coverage(drawing(side), centre, mark, px, py);
                        if cover > best.0 {
                            best = (cover, drawn[(y as u32 * side + x as u32) as usize]);
                        }
                    }
                }
                best.1
            };
            let close = |got: [u8; 4], want: [u8; 3], slack: u8| {
                (0..3).all(|c| got[c].abs_diff(want[c]) <= slack) && got[3] == 255
            };
            assert!(
                close(at(top), WINDOWS_TILE.top_star, 8),
                "{side}: {:?}",
                at(top)
            );
            assert!(
                close(at(left), WINDOWS_TILE.lower_stars, 8),
                "{side}: {:?}",
                at(left)
            );
            assert!(
                close(at(right), WINDOWS_TILE.lower_stars, 8),
                "{side}: {:?}",
                at(right)
            );
            let middle = pixel(side, side / 2, side * 88 / 100);
            assert!(
                close(middle, WINDOWS_TILE.background, 2),
                "{side}: {middle:?}"
            );
            assert_eq!(pixel(side, 0, 0)[3], 0, "the corner is rounded off");
        }
    }

    #[test]
    fn at_16_px_three_separate_stars_show() {
        // Between the stars there is tile, so they never run into one.
        let side = 16;
        let mark = mark_size(16.0);
        let offset = (16.0 - mark) / 2.0;
        let [top, left, right] = star_centres(drawing(side));
        let gap = |a: (f32, f32), b: (f32, f32)| {
            let (x, y) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            pixel(
                side,
                (offset + x * mark / 100.0) as u32,
                (offset + y * mark / 100.0) as u32,
            )
        };
        for between in [gap(left, right), gap(top, left), gap(top, right)] {
            assert!(
                between[..3]
                    .iter()
                    .zip(WINDOWS_TILE.top_star)
                    .all(|(g, s)| g.abs_diff(s) > 40),
                "{between:?}"
            );
            assert!(
                between[..3]
                    .iter()
                    .zip(WINDOWS_TILE.lower_stars)
                    .all(|(g, s)| g.abs_diff(s) > 40),
                "{between:?}"
            );
        }
    }

    /// The committed tile of `tile`, read back from its file.
    fn committed_tile(tile: &Tile) -> (u32, Vec<[u8; 4]>) {
        let path = super::super::tile_folder().join(format!("{}.png", tile.theme));
        let file = std::fs::read(&path).unwrap_or_else(|_| panic!("{}", path.display()));
        png::decode(&file)
    }

    /// The pixel nearest to a point of the mark's 100 × 100 box on a tile.
    fn mark_pixel(pixels: &[[u8; 4]], side: u32, point: (f32, f32)) -> [u8; 4] {
        let mark = mark_size(side as f32);
        let offset = (side as f32 - mark) / 2.0;
        let (x, y) = (
            (offset + point.0 * mark / 100.0) as u32,
            (offset + point.1 * mark / 100.0) as u32,
        );
        pixels[(y * side + x) as usize]
    }

    fn solid(rgb: [u8; 3]) -> [u8; 4] {
        [rgb[0], rgb[1], rgb[2], 255]
    }

    #[test]
    fn the_committed_tiles_are_what_the_command_makes() {
        for tile in &TILES {
            let path = super::super::tile_folder().join(format!("{}.png", tile.theme));
            let committed = std::fs::read(&path).expect("the committed tile");
            assert!(
                committed == tile_png(tile),
                "run `cargo xtask build-icon` and commit {}",
                path.display()
            );
        }
    }

    #[test]
    fn each_tile_file_shows_its_ground_and_its_stars_in_their_exact_colours() {
        for tile in &TILES {
            let (side, pixels) = committed_tile(tile);
            assert_eq!(side, TILE_SIZE, "{}", tile.theme);
            let [top, left, right] = star_centres(drawing(side));
            assert_eq!(
                mark_pixel(&pixels, side, top),
                solid(tile.top_star),
                "{}",
                tile.theme
            );
            assert_eq!(
                mark_pixel(&pixels, side, left),
                solid(tile.lower_stars),
                "{}",
                tile.theme
            );
            assert_eq!(
                mark_pixel(&pixels, side, right),
                solid(tile.lower_stars),
                "{}",
                tile.theme
            );
            let ground = pixels[(side * 88 / 100 * side + side / 2) as usize];
            assert_eq!(ground, solid(tile.background), "{}", tile.theme);
            // The middle of the top edge: the tile's edge, or its ground.
            let edge = pixels[(side / 2) as usize];
            assert_eq!(
                edge,
                solid(tile.border.unwrap_or(tile.background)),
                "{}",
                tile.theme
            );
            assert_eq!(pixels[0][3], 0, "{}: the corner is rounded off", tile.theme);
        }
    }

    #[test]
    fn the_light_tile_is_parchment_with_dark_brown_lower_stars_and_no_edge() {
        let warm = TILES
            .iter()
            .find(|tile| tile.theme == "warm-light")
            .expect("a Warm Light tile");
        let (side, pixels) = committed_tile(warm);
        let [_, left, right] = star_centres(drawing(side));
        assert_eq!(pixels[(side / 2) as usize], [0xF4, 0xEE, 0xE3, 255]);
        assert_eq!(mark_pixel(&pixels, side, left), [0x3B, 0x32, 0x28, 255]);
        assert_eq!(mark_pixel(&pixels, side, right), [0x3B, 0x32, 0x28, 255]);
        let ground = pixels
            .iter()
            .filter(|p| **p == [0xF4, 0xEE, 0xE3, 255])
            .count();
        assert!(ground * 2 > pixels.len(), "parchment is the ground");
    }

    #[test]
    fn the_large_tiles_draw_petal_stars() {
        assert_eq!(drawing(TILE_SIZE), Drawing::Petals);
    }

    #[test]
    fn the_windows_icon_is_the_slate_dark_tile() {
        assert_eq!(WINDOWS_TILE.theme, "slate-dark");
    }
}
