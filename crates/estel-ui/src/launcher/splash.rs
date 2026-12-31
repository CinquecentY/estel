//! The line under the launcher's wordmark: the tagline on the very first
//! launch, then one line of the pool per program start, never the same
//! line twice in a row.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Global, IntoElement, ParentElement, Role, Styled, TestSupportExt, div, px,
};

use super::MONO_FONT;
use crate::keymap::{self, Platform, Shortcut};
use crate::prose::pins::{TINT_ALPHA, TINT_PAD_X, TINT_PAD_Y, TINT_RADIUS};
use crate::shown_text as shown;
use crate::theme::{Theme, Token};

/// What the launcher shows under its wordmark during this program start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Splash {
    Tagline,
    /// The line at this place in the pool.
    Line(usize),
}

impl Global for Splash {}

/// A piece of a splash line as it is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    Plain(String),
    /// A marker in its editing look, in the colour of `Token`.
    Marker(String, Token),
    /// Keys or a file name, in the mono face.
    Mono(String),
}

/// The lines of the pool that speak of what this build cannot do yet.
pub const SKIPPED: [&str; 5] = [
    "[IDEA: Add your own marker types in Settings.]",
    "Check your Stash.",
    "Hover a name to see what they\u{2019}re all about.",
    "F2 once, rename everywhere.",
    "History remembers every draft.",
];

/// The marker names a splash line may hold and the colour of each. They
/// are the program's own, never a writer's type.
const MARKERS: [(&str, Token); 3] = [
    ("TODO", Token::MarkerTodo),
    ("RETCON", Token::MarkerRetcon),
    ("IDEA", Token::CanonLore),
];

/// The keys a splash line may name, longest first, and the shortcut whose
/// keys stand in their place on each system.
const KEYS: [(&str, Option<Shortcut>); 3] = [
    ("Ctrl+K Z", Some(Shortcut::ZenMode)),
    ("Ctrl+P", Some(Shortcut::QuickOpen)),
    ("F2", None),
];

/// The line at `at` in the pool.
pub fn line(at: usize) -> Option<&'static str> {
    estel_assets::SPLASH_LINES.lines().nth(at)
}

/// The places in the pool of the lines that may show.
pub fn usable() -> Vec<usize> {
    estel_assets::SPLASH_LINES
        .lines()
        .enumerate()
        .filter(|(_, line)| !SKIPPED.contains(line))
        .map(|(at, _)| at)
        .collect()
}

/// The line to show after `last`, among `usable`, by `seed`: never `last`
/// unless it is the only one. A `last` that is no usable line counts as
/// none.
pub fn pick(last: Option<i64>, usable: &[usize], seed: u64) -> Option<usize> {
    let last = last
        .and_then(|last| usize::try_from(last).ok())
        .filter(|last| usable.contains(last));
    let choices: Vec<usize> = usable
        .iter()
        .copied()
        .filter(|&at| Some(at) != last)
        .collect();
    if choices.is_empty() {
        return usable.first().copied();
    }
    Some(choices[(seed % choices.len() as u64) as usize])
}

/// A seed from the time since the epoch in nanoseconds and the process.
/// The clock may count only whole 100 ns, so the time is taken in those
/// steps and mixed with the process until every bit of the seed moves.
pub fn seed_of(nanos: u128, process: u32) -> u64 {
    let steps = (nanos / 100) as u64;
    let mut z = (steps ^ (u64::from(process) << 32)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// What this program start shows: the tagline until a first launch is
/// done, then a line of the pool.
pub fn decide(first_launch_completed: Option<bool>, last: Option<i64>, seed: u64) -> Splash {
    if first_launch_completed != Some(true) {
        return Splash::Tagline;
    }
    pick(last, &usable(), seed).map_or(Splash::Tagline, Splash::Line)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The length of the marker `text` starts with, and its colour.
fn marker(text: &str) -> Option<(usize, Token)> {
    let inner = text.strip_prefix('[')?;
    let name_len = inner
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(inner.len());
    let (_, token) = MARKERS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(&inner[..name_len]))?;
    let after = &inner[name_len..];
    let len = match after.chars().next()? {
        ']' => 1,
        ':' => {
            after
                .find(']')
                .filter(|&end| !after[..end].contains(['[', '\n']))?
                + 1
        }
        _ => return None,
    };
    Some((1 + name_len + len, *token))
}

/// The keys `text` starts with, as a whole word, as they show on `platform`.
fn key(text: &str, platform: Platform) -> Option<(usize, Run)> {
    KEYS.iter().find_map(|(keys, shortcut)| {
        let rest = text.strip_prefix(keys)?;
        if rest.chars().next().is_some_and(is_word) {
            return None;
        }
        let shown = match shortcut {
            Some(shortcut) => keymap::shown(*shortcut, platform).plain(),
            None => (*keys).to_owned(),
        };
        Some((keys.len(), Run::Mono(shown)))
    })
}

/// The length of the file name `text` starts with: a word, a dot and an
/// extension of letters.
fn file_name(text: &str) -> Option<usize> {
    let stem = text
        .find(|c: char| !(is_word(c) || c == '-'))
        .unwrap_or(text.len());
    let extension = text[stem..].strip_prefix('.').filter(|_| stem > 0)?;
    let letters = extension
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(extension.len());
    let ends = !extension[letters..].chars().next().is_some_and(is_word);
    (letters > 0 && ends).then_some(stem + 1 + letters)
}

/// The pieces `line` is drawn in on `platform`, left to right.
pub fn runs(line: &str, platform: Platform) -> Vec<Run> {
    let mut runs = Vec::new();
    let mut plain = String::new();
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        let rest = &line[at..];
        let starts_word = !line[..at].chars().next_back().is_some_and(is_word);
        let found = marker(rest)
            .map(|(len, token)| (len, Run::Marker(rest[..len].to_owned(), token)))
            .or_else(|| starts_word.then(|| key(rest, platform)).flatten())
            .or_else(|| {
                starts_word
                    .then(|| file_name(rest))
                    .flatten()
                    .map(|len| (len, Run::Mono(rest[..len].to_owned())))
            });
        match found {
            Some((len, run)) => {
                if !plain.is_empty() {
                    runs.push(Run::Plain(std::mem::take(&mut plain)));
                }
                runs.push(run);
                at += len;
            }
            None => {
                plain.push(c);
                at += c.len_utf8();
            }
        }
    }
    if !plain.is_empty() {
        runs.push(Run::Plain(plain));
    }
    runs
}

/// The size of the line's text, its line box and the space above it. The
/// box is the face's own line, 16.95 px, taken to a whole pixel.
pub const SPLASH_TEXT: f32 = 14.0;
pub const SPLASH_LINE: f32 = 18.0;
pub const SPLASH_GAP: f32 = 6.0;
/// The sizes of markers and of mono text, as shares of the line's.
const MARKER_SHARE: f32 = 0.8;
const MONO_SHARE: f32 = 0.85;
/// The line box of a run in the mono face, as a share of its size, so that
/// runs standing on one bottom share a baseline with the line.
const MONO_LINE: f32 = 1.2;

/// The line `splash` shows, drawn on one line under the wordmark.
pub(crate) fn element(splash: Splash, platform: Platform, theme: &Theme) -> AnyElement {
    let text = match splash {
        Splash::Line(at) => line(at).unwrap_or(shown::TAGLINE),
        Splash::Tagline => shown::TAGLINE,
    };
    let pieces = runs(text, platform);
    let spoken: String = pieces
        .iter()
        .map(|run| match run {
            Run::Plain(text) | Run::Marker(text, _) | Run::Mono(text) => text.as_str(),
        })
        .collect();
    let mono = |share: f32| {
        div()
            .font_family(MONO_FONT)
            .text_size(px(SPLASH_TEXT * share))
            .line_height(px(SPLASH_TEXT * share * MONO_LINE))
    };
    div()
        .id("launcher-splash")
        .role(Role::Label)
        .aria_label(spoken)
        .flex()
        .items_end()
        .whitespace_nowrap()
        .text_size(px(SPLASH_TEXT))
        .line_height(px(SPLASH_LINE))
        .text_color(theme.color(Token::TextSecondary).rgba())
        .children(pieces.into_iter().map(|run| match run {
            Run::Plain(text) => div().italic().child(text).into_any_element(),
            Run::Marker(text, token) => {
                let colour = theme.color(token).rgba();
                mono(MARKER_SHARE)
                    .px(px(TINT_PAD_X))
                    .py(px(TINT_PAD_Y))
                    .rounded(px(TINT_RADIUS))
                    .text_color(colour)
                    .bg({
                        let mut tint = colour;
                        tint.a = TINT_ALPHA;
                        tint
                    })
                    .child(text)
                    .into_any_element()
            }
            Run::Mono(text) => mono(MONO_SHARE).child(text).into_any_element(),
        }))
        .test_support()
        .into_any_element()
}
