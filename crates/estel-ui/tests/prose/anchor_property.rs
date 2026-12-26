//! The page keeps the text of the row the writer is reading where it was
//! when the room the rows lift changes, wherever the caret and the page are.
//!
//! Generated pages (paragraphs of one to four rows, notes of one to three
//! lines, headings, quotes, list items) are put in every kind of place: the
//! caret at the start and at the end of a row (both sides of a wrap), with and
//! without a selection, on and off the screen, with the page at its top, in
//! the middle, at its bottom, and shorter than the pane. Each event that
//! changes a lift is applied: the key that opens the notes and the key that
//! puts them away, a marker opened for editing and left again by two ways,
//! and a note that has more lines when it is a pin again. The row's text must
//! be where it was on the frame of the change and on the two after it,
//! wherever the ends of the page allow; and ten presses of the key in a row
//! leave the page where it was.

use estel_ui::prose::caret::pos_of;
use estel_ui::prose::frame::RowGeometry;
use gpui_kit::test::TestWindowExt;

use super::caret::{head, key};
use super::common::activate;
use super::edit::type_text;
use super::page::Page;

/// How many generated pages. Each is put through all the events.
const PAGES: u64 = 8;

struct Rng(u64);

impl Rng {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below
    }
}

const WORDS: [&str; 12] = [
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet",
    "kilo", "lima",
];

/// What a generated block holds that the events need to know.
struct Made {
    /// Where the marker starts in the block's text, and how long it is, for
    /// each marker.
    markers: Vec<(usize, usize)>,
}

fn words(rng: &mut Rng, count: usize) -> String {
    (0..count)
        .map(|_| WORDS[rng.next(WORDS.len())])
        .collect::<Vec<_>>()
        .join(" ")
}

fn page_of(seed: u64, blocks: usize) -> (String, Vec<Made>) {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut text = String::new();
    let mut made = Vec::new();
    let mut previous_prefix = "";
    for at in 0..blocks {
        let (mut prefix, mut body_words) = match rng.next(7) {
            0 => ("# ", 3 + rng.next(8)),
            1 => ("> ", 5 + rng.next(40)),
            2 => ("- ", 3 + rng.next(30)),
            _ => ("", 4 + rng.next(60)),
        };
        // Quotes and list items that follow each other would be one block.
        if !previous_prefix.is_empty() && prefix != "# " {
            (prefix, body_words) = ("", 4 + rng.next(60));
        }
        if at + 1 == blocks {
            // The last block is a paragraph of a few words, so that a pin
            // stands on its one row at the bottom of the page.
            (prefix, body_words) = ("", 6 + rng.next(8));
        }
        previous_prefix = prefix;
        let mut body = words(&mut rng, body_words);
        let mut markers = Vec::new();
        // The last block of a page always holds a pin.
        let pins = if at + 1 == blocks {
            1 + rng.next(2)
        } else {
            rng.next(3)
        };
        for _ in 0..pins {
            let note = if at + 1 == blocks {
                2
            } else {
                [2, 12, 30][rng.next(3)]
            };
            let marker = format!(
                "[{}: {}]",
                ["TODO", "RETCON"][rng.next(2)],
                words(&mut rng, note)
            );
            // At a space of the text, so the marker has a word on each side.
            let spaces: Vec<usize> = body.match_indices(' ').map(|(at, _)| at).collect();
            let at = if spaces.is_empty() {
                body.len()
            } else if at + 1 == blocks {
                // Before the last word: the pin is on the last row of the page.
                spaces[spaces.len() - 1] + 1
            } else {
                spaces[rng.next(spaces.len())] + 1
            };
            if markers
                .iter()
                .any(|(start, len): &(usize, usize)| at < start + len + 1)
            {
                continue;
            }
            body.insert_str(at, &format!("{marker} "));
            markers.push((at, marker.len()));
        }
        // A marker inserted before another one moves it along.
        markers.sort();
        text.push_str(prefix);
        text.push_str(&body);
        text.push_str("\n\n");
        made.push(Made { markers });
    }
    (text, made)
}

fn wheel(page: &mut Page, delta: f32) {
    page.with_window(|window, cx| {
        window.scroll(
            "prose-editor",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(delta))),
            cx,
        );
    });
}

fn geometry(page: &Page) -> Vec<RowGeometry> {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).rows().to_vec()
    })
}

fn scroll(page: &Page) -> f64 {
    super::caret::scroll_top(page)
}

/// Whether the page's ends forbid putting a row that stands `moved` pixels
/// lower than it was back: the scroll that would do it lies outside the page.
fn forbidden(page: &mut Page, moved: f32) -> bool {
    let height =
        page.with_window(|window, _| f32::from(window.find("prose-editor").bounds().size.height));
    let total = page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).page().total_height()
    });
    let wanted = scroll(page) + f64::from(moved);
    wanted < -0.5 || wanted > (total - f64::from(height)).max(0.0) + 0.5
}

/// The row the writer is reading when a key is pressed: the one that holds
/// the caret as the key leaves it, when the old layout shows it on the screen,
/// else the one at the top. It is named by the byte the caret is at and its
/// side of a wrap, which is what finds it again in rows that wrap otherwise.
#[derive(Debug, Clone)]
struct Kept {
    block: usize,
    byte: usize,
    upstream: bool,
    y: f32,
}

fn holding(
    rows: &[RowGeometry],
    block: usize,
    byte: usize,
    upstream: bool,
) -> Option<&RowGeometry> {
    let holding: Vec<&RowGeometry> = rows
        .iter()
        .filter(|row| row.block == Some(block) && row.range.start <= byte && byte <= row.range.end)
        .collect();
    if upstream {
        holding.first().copied()
    } else {
        holding.last().copied()
    }
}

/// Presses `keys`, and gives the row that was being read, found in the rows
/// of the frame before.
fn pressing(page: &mut Page, keys: &str) -> Option<Kept> {
    let before = geometry(page);
    key(page, keys);
    let (byte, upstream, block) = page.view.read_with(&page.cx, |window, cx| {
        let prose = window.prose().read(cx);
        let session = window.session().read(cx);
        let selection = prose.selection()?;
        let pos = pos_of(session, prose.page().slots(), &selection.head)?;
        Some((pos.byte, pos.upstream, pos.block))
    })?;
    if let Some(row) =
        holding(&before, block, byte, upstream).filter(|row| row.y + row.height > 0.0)
    {
        return Some(Kept {
            block,
            byte,
            upstream,
            y: row.y,
        });
    }
    let row = before
        .iter()
        .find(|row| row.block.is_some() && row.y + row.height > 0.0)?;
    Some(Kept {
        block: row.block?,
        byte: row.range.start,
        upstream: false,
        y: row.y,
    })
}

/// Where the text of `kept` stands now.
fn now(page: &Page, kept: &Kept) -> Option<f32> {
    holding(&geometry(page), kept.block, kept.byte, kept.upstream).map(|row| row.y)
}

/// The row is where it was on this frame and the two after it, or the page
/// is at an end and could not hold it.
fn holds(page: &mut Page, kept: &Kept, what: &str) -> Result<(), String> {
    for frame in 0..3 {
        let y = now(page, kept);
        let moved = y.map(|y| y - kept.y);
        let ok = moved.is_some_and(|d| d.abs() < 0.6);
        if !ok && !moved.is_some_and(|d| forbidden(page, d)) {
            return Err(format!(
                "{what}, frame {frame}: {kept:?} is at {y:?}, scroll {}",
                scroll(page)
            ));
        }
        page.frame();
    }
    Ok(())
}

/// The caret goes to the start of block `target` (a key per paragraph), then
/// by the rest of `moves`.
fn go_to(page: &mut Page, target: usize, moves: &str) {
    // The keys come one after the other with a frame only at the end.
    page.with_window(|window, cx| {
        window.press("ctrl-home", cx);
        for _ in 0..target {
            window.press("ctrl-down", cx);
        }
    });
    if !moves.is_empty() {
        key(page, moves);
    }
}

fn editing(page: &Page) -> bool {
    page.view.read_with(&page.cx, |window, cx| {
        window.prose().read(cx).editing(cx).is_some()
    })
}

/// Where the page is when the event comes.
#[derive(Debug, Clone, Copy)]
enum Scroll {
    Top,
    Middle(usize),
    Bottom,
    Stay,
}

fn scrolled(page: &mut Page, how: Scroll) {
    match how {
        Scroll::Top => wheel(page, 1.0e6),
        Scroll::Bottom => wheel(page, -1.0e6),
        Scroll::Middle(by) => {
            wheel(page, 1.0e6);
            wheel(page, -(by as f32));
        }
        Scroll::Stay => {}
    }
    page.frame();
}

/// Whether the row of `block` that holds `byte` is wholly on the screen.
fn on_screen(page: &mut Page, block: usize, byte: usize) -> bool {
    let height =
        page.with_window(|window, _| f32::from(window.find("prose-editor").bounds().size.height));
    geometry(page).iter().any(|row| {
        row.block == Some(block)
            && row.range.start <= byte
            && byte <= row.range.end
            && row.y >= 0.0
            && row.y + row.height <= height
    })
}

/// Puts the caret in front of the marker `(start, _)` of `block` and opens
/// it with one more key. False when the marker is not on the screen.
fn enter_marker(page: &mut Page, block: usize, start: usize, how: Scroll) -> Option<Kept> {
    go_to(page, block, "");
    scrolled(page, how);
    if !on_screen(page, block, start - 1) {
        return None;
    }
    let (x, y) = super::pointer::point_of(page, 0, block, start - 1);
    super::pointer::press(page, (x, y), 1, gpui_kit::Modifiers::default());
    key(page, "right");
    if head(page).2 != start || head(page).1 != block {
        return None;
    }
    let kept = pressing(page, "right")?;
    editing(page).then_some(kept)
}

/// The caret goes to the end of the page and back into the last marker from
/// its right, the way the writer walks into it. The row it is on is then the
/// last row of the page, at the bottom of the pane.
fn enter_from_the_end(page: &mut Page) -> Option<Kept> {
    key(page, "ctrl-end");
    for _ in 0..60 {
        if editing(page) {
            return pressing(page, "left");
        }
        key(page, "left");
    }
    None
}

fn toggles(
    seed: u64,
    label: &str,
    text: &str,
    target: usize,
    moves: &str,
    how: Scroll,
) -> Vec<String> {
    let mut failures = Vec::new();
    let mut page = open_page(text);
    go_to(&mut page, target, moves);
    scrolled(&mut page, how);
    let start = scroll(&page);
    // Ten toggles on half of the pages, four on the others.
    let count = if seed % 2 == 0 { 10 } else { 4 };
    for press in 0..count {
        let Some(kept) = pressing(&mut page, "ctrl-k m") else {
            break;
        };
        if press < 2 {
            if let Err(why) = holds(&mut page, &kept, &format!("toggle {press}")) {
                failures.push(format!("{label}: {why}"));
                return failures;
            }
        } else {
            page.frame();
        }
    }
    let end = scroll(&page);
    if (end - start).abs() > 0.5 {
        failures.push(format!(
            "{label}: {count} toggles moved the page {start} -> {end}"
        ));
    }
    failures
}

/// Walks the caret on, by words, to the end of the marker's source.
fn to_the_end_of(page: &mut Page, block: usize, end: usize) {
    for _ in 0..80 {
        let (_, at_block, byte) = head(page);
        if at_block != block || byte + 2 >= end {
            break;
        }
        // A few words at a time, with a frame at the end of each few.
        page.with_window(|window, cx| {
            for _ in 0..4 {
                window.press("ctrl-right", cx);
            }
        });
    }
}

/// One generated page, with the page put one way and the caret another.
fn failures_of(seed: u64) -> Vec<String> {
    let blocks = [3, 8, 5, 12][((seed / 2) % 4) as usize];
    let (text, made) = page_of(seed, blocks);
    assert_eq!(
        super::edit::blocks(&open_page(&text), 0).len(),
        blocks,
        "seed {seed}: the page has the blocks that were made"
    );
    let mut rng = Rng(seed ^ 0xABCD);
    let how = [
        Scroll::Top,
        Scroll::Middle(300 + rng.next(900)),
        Scroll::Bottom,
        Scroll::Stay,
    ][(seed % 4) as usize];
    let placings = [
        "home",
        "end",
        "down home",
        "down end",
        "down right right right",
        "end shift-left shift-left",
        "home shift-end",
        "down end shift-down",
    ];
    let target = rng.next(blocks);
    let moves = placings[rng.next(placings.len())];
    let label = format!("seed {seed}, blocks {blocks}, block {target}, {moves:?}, {how:?}");
    let mut failures = toggles(seed, &label, &text, target, moves, how);
    let with_markers: Vec<(usize, (usize, usize))> = made
        .iter()
        .enumerate()
        .filter(|(_, made)| !made.markers.is_empty())
        .map(|(index, made)| (index, made.markers[0]))
        .collect();
    if with_markers.is_empty() {
        return failures;
    }
    // At the bottom of the page the pin is in the last rows.
    let (block, (start, len)) = match how {
        Scroll::Bottom => *with_markers.last().expect("a pin"),
        _ => with_markers[rng.next(with_markers.len())],
    };
    if start == 0 {
        return failures;
    }
    let label = format!("{label}, marker {block}:{start}+{len}");
    // A marker opened for editing and left again, with the notes open.
    let leavings = [["escape", "end"][(seed as usize / 4) % 2]];
    for leaving in leavings {
        let mut page = open_page(&text);
        key(&mut page, "ctrl-k m");
        page.frame();
        let entered = match how {
            Scroll::Bottom => enter_from_the_end(&mut page),
            _ => enter_marker(&mut page, block, start, how),
        };
        let Some(entered) = entered else {
            continue;
        };
        if let Err(why) = holds(&mut page, &entered, "entering") {
            failures.push(format!("{label}: {why}"));
            return failures;
        }
        // On to the end of the marker's source, where leaving it puts the
        // caret on the same row.
        if !matches!(how, Scroll::Bottom) {
            to_the_end_of(&mut page, block, start + len);
        }
        if seed % 3 == 0 && !matches!(how, Scroll::Bottom) {
            // A note that has more lines when it is a pin again.
            type_text(&mut page, &format!(" {}", words(&mut rng, 40)));
        }
        let Some(kept) = pressing(&mut page, leaving) else {
            continue;
        };
        if let Err(why) = holds(&mut page, &kept, "leaving") {
            failures.push(format!("{label}, leaving by {leaving}: {why}"));
        }
    }
    failures
}

fn open_page(text: &str) -> Page {
    let mut page = super::caret::open(&[("a.md".to_owned(), text.to_owned())]);
    activate(&mut page);
    page.cx.update(|cx| cx.set_reduce_motion(true));
    page
}

#[test]
fn the_row_being_read_keeps_its_place_whenever_a_lift_changes() {
    let mut failures = Vec::new();
    for seed in 0..PAGES {
        failures.extend(failures_of(seed));
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
