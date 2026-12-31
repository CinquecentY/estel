//! The prose backdrop behind the launcher: a page of the scene a recent
//! project was closed on, beside its outline, revised over sixteen seconds
//! under a layer that keeps both faint, and still once the revision is done.
//! A list with no such page shows the first page of a well-known novel.

mod draw;

use std::time::Instant;

use estel_io::recent::{Kind, OutlineLine, RecentProject};
use gpui_kit::{Subscription, Task};

use crate::prose::motion::{RISE, SETTLE};
use crate::shown_text as shown;

/// One revision, in seconds, and the layer it is drawn under.
pub const LOOP: f32 = 16.0;
pub const LAYER: f32 = 0.62;
/// Where the backdrop stands with reduced motion: every revision done.
pub const STILL_AT: f32 = 12.5;

const FADE_IN: f32 = 0.35;
const FADE_OUT_AT: f32 = 13.6;
const FADE_OUT: f32 = 1.0;
/// The outline's lines slide in one after another, 8 px from the left.
const LINE_FIRST: f32 = 0.4;
const LINE_STEP: f32 = 0.45;
const LINE_SLIDE: f32 = 0.4;
const LINE_SHIFT: f32 = 8.0;
/// Each of the first four quotes turns halfway through its 200 ms fade,
/// the first at 1.6 s.
const QUOTE_FIRST: f32 = 1.7;
const QUOTE_STEP: f32 = 0.16;
const QUOTES: usize = 4;
const DASH_AT: f32 = 4.2;
/// The first page underlines three names, each over 700 ms.
const NAMES_AT: [f32; 3] = [3.2, 4.1, 5.0];
const NAME_DRAWN: f32 = 0.7;
const PIN_RISES: f32 = 5.3;
const PIN_RISE: f32 = 0.2;
const PIN_OPENS: f32 = 5.9;
const LIT_PROJECT: f32 = 9.1;
const LIT_FIRST: f32 = 6.4;
const LIT_FOR: f32 = 0.3;

/// The first page's outline: each line's words; the second is current.
const FIRST_WORDS: [u64; 7] = [40_000, 850, 1_100, 2_100, 1_400, 1_000, 2_800];
const FIRST_CURRENT: usize = 1;

/// A page the backdrop shows: the first page of the novel, or the entry of
/// the recent list at this place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Fallback,
    Entry(usize),
}

/// How long the launcher may wait before the backdrop changes: not at all
/// while a part of it moves, else this many seconds.
#[derive(Debug, Clone, Copy)]
pub enum Wait {
    Now,
    For(f32),
}

/// What the revision has reached at a time of the loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// How far the page and the outline are in, from 0 to 1.
    pub panels: f32,
    /// How many of the first four quotes are typographic.
    pub quotes: usize,
    /// Whether the first em dash is one.
    pub dash: bool,
    /// How much of each name of the first page is underlined.
    pub underlines: [f32; 3],
    /// How far the first pin has risen, and whether it has begun to open.
    pub pin: f32,
    pub pin_opens: bool,
    /// How far the current line of the outline is lit.
    pub lit: f32,
}

/// The pages of `list`: the first three entries that keep a snippet take
/// turns; with none, the first page of the novel.
pub fn shown(list: &[RecentProject]) -> Vec<Page> {
    let pages: Vec<Page> = list
        .iter()
        .take(3)
        .enumerate()
        .filter(|(_, entry)| entry.backdrop.is_some())
        .map(|(at, _)| Page::Entry(at))
        .collect();
    if pages.is_empty() {
        vec![Page::Fallback]
    } else {
        pages
    }
}

/// The page shown `elapsed` seconds after the backdrop started, and how far
/// into its loop it is.
pub fn page_at(pages: &[Page], elapsed: f32) -> (Page, f32) {
    let round = (elapsed / LOOP).floor();
    let page = pages
        .get(round as usize % pages.len().max(1))
        .copied()
        .unwrap_or(Page::Fallback);
    (page, elapsed - round * LOOP)
}

/// From 0 to 1: how far `t` is into the span of `length` from `start`.
fn share(t: f32, start: f32, length: f32) -> f32 {
    ((t - start) / length).clamp(0.0, 1.0)
}

/// The span eased out, as CSS's `ease-out` is.
fn eased(at: f32) -> f32 {
    if at <= 0.0 {
        0.0
    } else if at >= 1.0 {
        1.0
    } else {
        gpui_kit::base::animation::cubic_bezier(0.0, 0.0, 0.58, 1.0)(at)
    }
}

fn lit_at(fallback: bool) -> f32 {
    if fallback { LIT_FIRST } else { LIT_PROJECT }
}

/// What the revision has reached at `t`, on the first page or a project's.
pub fn moment(t: f32, fallback: bool) -> Moment {
    let panels = if t < FADE_OUT_AT {
        share(t, 0.0, FADE_IN)
    } else {
        1.0 - share(t, FADE_OUT_AT, FADE_OUT)
    };
    let quotes = (0..QUOTES)
        .filter(|&at| t >= QUOTE_FIRST + QUOTE_STEP * at as f32)
        .count();
    let underlines = if fallback {
        NAMES_AT.map(|at| eased(share(t, at, NAME_DRAWN)))
    } else {
        [0.0; 3]
    };
    Moment {
        panels,
        quotes,
        dash: !fallback && t >= DASH_AT,
        underlines,
        pin: if fallback {
            0.0
        } else {
            eased(share(t, PIN_RISES, PIN_RISE))
        },
        pin_opens: !fallback && t >= PIN_OPENS,
        lit: eased(share(t, lit_at(fallback), LIT_FOR)),
    }
}

/// How far the outline's line `index` is in at `t`, and how far left of
/// its place it is.
pub fn line(t: f32, index: usize) -> (f32, f32) {
    let shown = eased(share(t, LINE_FIRST + LINE_STEP * index as f32, LINE_SLIDE));
    (shown, -LINE_SHIFT * (1.0 - shown))
}

/// How long the launcher may wait at `t` before the backdrop changes, with
/// `lines` lines in the outline.
pub fn next_change(t: f32, lines: usize, fallback: bool) -> Wait {
    let pin_open = (RISE + SETTLE).as_secs_f32();
    let mut moving = vec![
        (0.0, FADE_IN),
        (FADE_OUT_AT, FADE_OUT),
        (lit_at(fallback), LIT_FOR),
    ];
    moving.extend((0..lines).map(|at| (LINE_FIRST + LINE_STEP * at as f32, LINE_SLIDE)));
    let mut turns: Vec<f32> = (0..QUOTES)
        .map(|at| QUOTE_FIRST + QUOTE_STEP * at as f32)
        .collect();
    if fallback {
        moving.extend(NAMES_AT.map(|at| (at, NAME_DRAWN)));
    } else {
        moving.extend([(PIN_RISES, PIN_RISE), (PIN_OPENS, pin_open)]);
        turns.push(DASH_AT);
    }
    if moving
        .iter()
        .any(|&(start, length)| t >= start && t < start + length)
    {
        return Wait::Now;
    }
    let next = moving
        .iter()
        .map(|&(start, _)| start)
        .chain(turns)
        .filter(|&start| start > t)
        .fold(LOOP, f32::min);
    Wait::For(next - t)
}

/// The text with the first four quotes (on the first page, the first four
/// of each of its two quoted paragraphs) straight until `quotes` of them
/// turned, and a project's first em dash typed as two hyphens until `dash`.
fn revised(text: &str, quotes: usize, dash: bool, fallback: bool) -> String {
    let groups = if fallback { 2 } else { 1 };
    let mut out = String::with_capacity(text.len());
    let mut nth = 0;
    let mut dashed = fallback;
    for c in text.chars() {
        match c {
            '\u{201C}' | '\u{201D}' => {
                let (group, at) = (nth / QUOTES, nth % QUOTES);
                nth += 1;
                if group < groups && at >= quotes {
                    out.push('"');
                    continue;
                }
            }
            '\u{2014}' if !dashed => {
                dashed = true;
                if !dash {
                    out.push_str("--");
                    continue;
                }
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

/// What one page shows.
struct Content {
    header: String,
    title: String,
    text: String,
    outline: Vec<OutlineLine>,
    fallback: bool,
}

fn content(page: Page, list: &[RecentProject]) -> Content {
    if let Page::Entry(at) = page
        && let Some(entry) = list.get(at)
        && let Some(backdrop) = &entry.backdrop
    {
        return Content {
            header: format!(
                "{}{}{}",
                entry.title,
                shown::TITLE_SEPARATOR,
                backdrop.scene
            ),
            title: entry.title.clone(),
            text: backdrop.text.clone(),
            outline: backdrop
                .outline
                .iter()
                .take(estel_workspace::backdrop::OUTLINE_LINES)
                .cloned()
                .collect(),
            fallback: false,
        };
    }
    let outline = shown::BACKDROP_OUTLINE
        .split('|')
        .zip(FIRST_WORDS)
        .enumerate()
        .map(|(at, (title, words))| OutlineLine {
            kind: if at == 0 { Kind::Arc } else { Kind::Scene },
            title: title.to_owned(),
            words,
            current: at == FIRST_CURRENT,
        })
        .collect();
    Content {
        header: shown::BACKDROP_HEADER.to_owned(),
        title: shown::BACKDROP_TITLE.to_owned(),
        text: shown::BACKDROP_TEXT.to_owned(),
        outline,
        fallback: true,
    }
}

/// When the backdrop started, the one timer it waits on, and its pages laid
/// out.
#[derive(Default)]
pub struct Clock {
    started: Option<Instant>,
    /// Asked for on the first frame, which draws no backdrop.
    asked: bool,
    /// The timer that draws the next change, and when it is due; none
    /// while a part moves, and none while nobody can see the backdrop.
    pub timer: Option<(Task<()>, Instant)>,
    seen: Option<Subscription>,
    laid: Option<draw::Laid>,
}
