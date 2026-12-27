//! What one typed character does besides going in: curly quotes, the em dash,
//! the ellipsis, the block forms (`# `, `> `, `- `, `1. `) and the inline forms
//! (`*x*`, `**x**`, `***x***`, `~~x~~`).
//!
//! A typed character first goes in as ordinary typing. When a rule applies,
//! the conversion that follows is an edit of its own that works on the blocks
//! the typing left, so undoing it gives the typed characters back. Every edit
//! returned here applies to the blocks the one before it left.

use super::text::{replace_range, splice};
use super::{Draft, Edit, Point, Selection, floor, marks};
use crate::scene::{Block, BlockId, BlockKind, MarkFlags};

/// What the page knows when a character is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typing {
    /// Smart Typography is on: quotes, dashes and dots are converted.
    pub smart: bool,
    /// The em dash the previous keystroke made, while it still stands.
    pub dash: Option<DashFact>,
}

/// The one fact kept about the em dash the previous keystroke made: it holds
/// only while the caret is at `byte` of the block `block`, as it was at
/// revision `rev`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DashFact {
    pub block: BlockId,
    pub rev: u64,
    pub byte: usize,
}

/// What a conversion did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conversion {
    OpeningQuote,
    ClosingQuote,
    Apostrophe,
    EmDash,
    RevertDash,
    SceneBreak,
    Ellipsis,
    Heading(u8),
    Quote,
    Bullet,
    Numbered,
    Inline(MarkFlags),
    /// A typed `]` closed a marker that a typed backslash stood before: the
    /// backslash went and the marker is escaped plain text.
    EscapeMarker,
}

/// A typed character as edits.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    /// The edits in order, each for the blocks the edit before it left.
    pub edits: Vec<Edit>,
    /// Whether the first edit is the typed character going in as ordinary
    /// typing. When it is not, every edit is a conversion of text that was
    /// there (the third dash).
    pub literal: bool,
    /// The marks the next typed text carries, set by an inline form.
    pub pending: Option<MarkFlags>,
    /// The dash fact to keep after these edits.
    pub dash: Option<DashFact>,
    /// What the conversions were, in order.
    pub kinds: Vec<Conversion>,
}

/// What `c` typed at `selection` does. `flags` are the marks the typed
/// character carries (armed marks), or the marks of the character before it.
/// `None` when the typed character changes nothing.
pub fn type_char(
    blocks: &[Block],
    selection: Selection,
    c: char,
    flags: Option<MarkFlags>,
    typing: &Typing,
) -> Option<Typed> {
    if typing.smart
        && c == '-'
        && selection.is_caret()
        && let Some(typed) = revert_dash(blocks, selection, typing)
    {
        return Some(typed);
    }
    let literal = splice(blocks, selection, c.encode_utf8(&mut [0; 4]), flags)?;
    // Marks the typed character was given, armed or taken from the character
    // before it, but the edit took off it again (a marker it closed carries
    // none) stay armed for what is typed next.
    let given = flags.or_else(|| {
        let start = selection.start();
        blocks
            .get(start.index)
            .map(|block| super::marks::flags_before(block.marks(), start.byte))
    });
    let held = given.filter(|given| {
        literal
            .change
            .inserted
            .iter()
            .find(|block| block.id == literal.head.block)
            .is_some_and(|block| {
                super::marks::flags_before(block.marks(), literal.head.byte) != *given
            })
    });
    let plain = |literal: Edit| Typed {
        edits: vec![literal],
        literal: true,
        pending: held,
        dash: None,
        kinds: Vec::new(),
    };
    if !matches!(c, '"' | '\'' | '-' | '.' | ' ' | '*' | '~' | ']') {
        return Some(plain(literal));
    }
    // The block the character went into, as the typing left it.
    let place = literal
        .change
        .inserted
        .iter()
        .position(|block| block.id == literal.head.block);
    let Some(position) = place else {
        return Some(plain(literal));
    };
    let block = &literal.change.inserted[position];
    let caret = literal.head.byte;
    let Some(plan) = plan(block, caret, c, typing) else {
        return Some(plain(literal));
    };

    let mut scratch = Scratch::around(blocks, literal.change.at, literal.change.removed.len());
    let mut edits = Vec::new();
    scratch.push(&mut edits, literal.clone());
    let index = literal.change.at + position - scratch.offset;
    let mut typed = Typed {
        edits: Vec::new(),
        literal: true,
        pending: None,
        dash: None,
        kinds: Vec::new(),
    };
    let block_form = matches!(plan, Plan::BlockForm { .. });
    let done = match plan {
        Plan::Replace {
            range,
            with,
            conversion,
            dash,
        } => scratch.replace_text(&mut edits, index, range, with, conversion, dash, &mut typed),
        Plan::BlockForm { kind, conversion } => {
            scratch.block_form(&mut edits, index, caret, kind, conversion, &mut typed)
        }
        Plan::Inline {
            open,
            close,
            flag,
            opener,
        } => scratch.inline_form(&mut edits, index, open, close, flag, opener, &mut typed),
        Plan::EscapeMarker { backslash } => {
            scratch.escape_marker(&mut edits, index, backslash, caret, &mut typed)
        }
    };
    if done.is_none() {
        return Some(plain(literal));
    }
    if block_form {
        // A block form leaves the armed marks as they were: they apply to
        // what is typed next, in the block it made. The characters of the form
        // took them as they were typed, so they are what the last one carries.
        let at = caret.saturating_sub(c.len_utf8());
        typed.pending = block
            .marks()
            .iter()
            .find(|mark| mark.range.contains(&at))
            .map(|mark| mark.flags);
    }
    typed.edits = edits;
    Some(typed)
}

/// The third dash: the em dash that the previous keystroke made becomes the
/// three typed hyphens, and on an otherwise empty paragraph the paragraph
/// becomes a scene break.
fn revert_dash(blocks: &[Block], selection: Selection, typing: &Typing) -> Option<Typed> {
    let fact = typing.dash?;
    let index = selection.head.index;
    let block = blocks.get(index)?;
    let byte = selection.head.byte;
    if block.id != fact.block || block.rev() != fact.rev || byte != fact.byte {
        return None;
    }
    if !matches!(
        block.kind(),
        BlockKind::Paragraph
            | BlockKind::Heading(_)
            | BlockKind::Blockquote
            | BlockKind::ListItem { .. }
    ) {
        return None;
    }
    let dash_start = byte.checked_sub('—'.len_utf8())?;
    if !block.text().is_char_boundary(byte) || block.text().get(dash_start..byte) != Some("—") {
        return None;
    }
    let empty_line =
        block.kind() == BlockKind::Paragraph && block.text().trim_matches([' ', '\t']) == "—";

    let mut scratch = Scratch::around(blocks, index, 1);
    let index = index - scratch.offset;
    let mut edits = Vec::new();
    let mut typed = Typed {
        edits: Vec::new(),
        literal: false,
        pending: None,
        dash: None,
        kinds: Vec::new(),
    };
    scratch.replace_text(
        &mut edits,
        index,
        dash_start..byte,
        "---",
        Conversion::RevertDash,
        false,
        &mut typed,
    )?;
    if empty_line {
        scratch.scene_break(&mut edits, index, blocks, &mut typed)?;
    }
    typed.edits = edits;
    Some(typed)
}

/// What a rule found to do.
enum Plan {
    /// Text of the block between two bytes becomes `with`.
    Replace {
        range: std::ops::Range<usize>,
        with: &'static str,
        conversion: Conversion,
        dash: bool,
    },
    /// The marker at the start of the paragraph goes and the block is `kind`.
    BlockForm {
        kind: BlockKind,
        conversion: Conversion,
    },
    /// The delimiters at `open` and `close` go and the text between has `flag`.
    Inline {
        open: std::ops::Range<usize>,
        close: std::ops::Range<usize>,
        flag: MarkFlags,
        /// The marks of the opening delimiter.
        opener: MarkFlags,
    },
    /// The backslash at `backslash` goes and the marker that follows it is
    /// escaped.
    EscapeMarker { backslash: usize },
}

fn text_kind(block: &Block) -> bool {
    matches!(
        block.kind(),
        BlockKind::Paragraph
            | BlockKind::Heading(_)
            | BlockKind::Blockquote
            | BlockKind::ListItem { .. }
    )
}

fn plan(block: &Block, caret: usize, c: char, typing: &Typing) -> Option<Plan> {
    if !text_kind(block) {
        return None;
    }
    let text = block.text();
    let start = caret.checked_sub(c.len_utf8())?;
    if text.get(start..caret) != Some(c.encode_utf8(&mut [0; 4])) {
        return None;
    }
    let before = &text[..start];
    match c {
        '"' | '\'' if typing.smart => {
            // A quote straight after a run of `*`, `_` or `~` is read by
            // what stands before that run.
            let before = before.trim_end_matches(['*', '_', '~']);
            let previous = before.chars().next_back();
            let opening = quote_opens(c, previous, OpenQuotes::after(before));
            let (with, conversion) = match (c, opening) {
                ('"', true) => ("\u{201C}", Conversion::OpeningQuote),
                ('"', false) => ("\u{201D}", Conversion::ClosingQuote),
                (_, true) => ("\u{2018}", Conversion::OpeningQuote),
                (_, false) => (
                    "\u{2019}",
                    if previous.is_some_and(|p| !is_dash(p)) {
                        Conversion::Apostrophe
                    } else {
                        Conversion::ClosingQuote
                    },
                ),
            };
            Some(Plan::Replace {
                range: start..caret,
                with,
                conversion,
                dash: false,
            })
        }
        '-' if typing.smart => {
            let rest = before.strip_suffix('-')?;
            (!rest.ends_with('-')).then(|| Plan::Replace {
                range: start - 1..caret,
                with: "—",
                conversion: Conversion::EmDash,
                dash: true,
            })
        }
        '.' if typing.smart => {
            let rest = before.strip_suffix("..")?;
            (!rest.ends_with('.')).then(|| Plan::Replace {
                range: start - 2..caret,
                with: "…",
                conversion: Conversion::Ellipsis,
                dash: false,
            })
        }
        ' ' => {
            if block.kind() != BlockKind::Paragraph {
                return None;
            }
            let (kind, conversion) = match before {
                "#" => (BlockKind::Heading(1), Conversion::Heading(1)),
                "##" => (BlockKind::Heading(2), Conversion::Heading(2)),
                "###" => (BlockKind::Heading(3), Conversion::Heading(3)),
                ">" => (BlockKind::Blockquote, Conversion::Quote),
                "-" => (
                    BlockKind::ListItem {
                        ordered: false,
                        index: 0,
                        depth: 0,
                    },
                    Conversion::Bullet,
                ),
                "1." => (
                    BlockKind::ListItem {
                        ordered: true,
                        index: 1,
                        depth: 0,
                    },
                    Conversion::Numbered,
                ),
                _ => return None,
            };
            Some(Plan::BlockForm { kind, conversion })
        }
        '*' | '~' => inline_plan(block, caret, c),
        ']' => {
            let marker = crate::marker::markers_in(text)
                .into_iter()
                .find(|marker| marker.range.end == caret)?;
            let slashes = text[..marker.range.start]
                .bytes()
                .rev()
                .take_while(|&byte| byte == b'\\')
                .count();
            (slashes % 2 == 1).then(|| Plan::EscapeMarker {
                backslash: marker.range.start - 1,
            })
        }
        _ => None,
    }
}

/// The quotes that stand open at a place of a paragraph.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OpenQuotes {
    pub double: bool,
    pub single: bool,
}

impl OpenQuotes {
    /// The quotes `text`, a paragraph up to a place, leaves open.
    pub fn after(text: &str) -> Self {
        let mut open = Self::default();
        let mut previous = None;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            open.pass(previous, c, chars.peek().copied());
            previous = Some(c);
        }
        open
    }

    /// Takes in `c`, which stands between `previous` and `next`. A curly
    /// quote opens or closes by its shape and a straight one by where it
    /// stands; an apostrophe inside a word does neither, and any other
    /// character changes nothing.
    pub fn pass(&mut self, previous: Option<char>, c: char, next: Option<char>) {
        let inside_word =
            previous.is_some_and(char::is_alphanumeric) && next.is_some_and(char::is_alphanumeric);
        match c {
            '\u{201C}' => self.double = true,
            '\u{201D}' => self.double = false,
            '\u{2018}' => self.single = true,
            '\u{2019}' if !inside_word => self.single = false,
            '"' => self.double = quote_opens(c, previous, *self),
            '\'' if !inside_word => self.single = quote_opens(c, previous, *self),
            _ => {}
        }
    }

    fn of(self, quote: char) -> bool {
        if quote == '"' {
            self.double
        } else {
            self.single
        }
    }
}

/// Whether the straight quote `quote` typed after `previous` opens: at the
/// start of the block, after white space, an opening bracket or an opening
/// quote. After a dash it closes when a quote of its kind is open in the
/// paragraph (`open`), and opens when none is.
pub(crate) fn quote_opens(quote: char, previous: Option<char>, open: OpenQuotes) -> bool {
    match previous {
        None => true,
        Some(c) if is_dash(c) => !open.of(quote),
        Some(c) => c.is_whitespace() || opens_after(c),
    }
}

/// The characters of the categories open punctuation (Ps) and initial quote
/// (Pi) that are in use; the whole of each category is not listed.
fn opens_after(c: char) -> bool {
    matches!(
        c,
        '(' | '[' | '{'
            | '\u{0F3A}' | '\u{0F3C}' | '\u{169B}' | '\u{201A}' | '\u{201E}' | '\u{2045}'
            | '\u{207D}' | '\u{208D}' | '\u{2308}' | '\u{230A}' | '\u{2329}'
            | '\u{2768}' | '\u{276A}' | '\u{276C}' | '\u{276E}' | '\u{2770}' | '\u{2772}'
            | '\u{2774}' | '\u{27C5}' | '\u{27E6}' | '\u{27E8}' | '\u{27EA}' | '\u{27EC}'
            | '\u{27EE}' | '\u{2983}' | '\u{2985}' | '\u{2987}' | '\u{2989}' | '\u{298B}'
            | '\u{298D}' | '\u{298F}' | '\u{2991}' | '\u{2993}' | '\u{2995}' | '\u{2997}'
            | '\u{29D8}' | '\u{29DA}' | '\u{29FC}' | '\u{2E22}' | '\u{2E24}' | '\u{2E26}'
            | '\u{2E28}' | '\u{2E42}' | '\u{3008}' | '\u{300A}' | '\u{300C}' | '\u{300E}'
            | '\u{3010}' | '\u{3014}' | '\u{3016}' | '\u{3018}' | '\u{301A}' | '\u{301D}'
            | '\u{FD3F}' | '\u{FE17}' | '\u{FE35}' | '\u{FE37}' | '\u{FE39}' | '\u{FE3B}'
            | '\u{FE3D}' | '\u{FE3F}' | '\u{FE41}' | '\u{FE43}' | '\u{FE47}' | '\u{FE59}'
            | '\u{FE5B}' | '\u{FE5D}' | '\u{FF08}' | '\u{FF3B}' | '\u{FF5B}' | '\u{FF5F}'
            | '\u{FF62}'
            // Initial quotes.
            | '\u{00AB}' | '\u{2018}' | '\u{201B}' | '\u{201C}' | '\u{201F}' | '\u{2039}'
            | '\u{2E02}' | '\u{2E04}' | '\u{2E09}' | '\u{2E0C}' | '\u{2E1C}' | '\u{2E20}'
    )
}

/// The characters of the category dash punctuation (Pd) that are in use.
fn is_dash(c: char) -> bool {
    matches!(
        c,
        '-' | '\u{058A}' | '\u{05BE}' | '\u{1400}' | '\u{1806}' | '\u{2010}'
            ..='\u{2015}'
                | '\u{2E17}'
                | '\u{2E1A}'
                | '\u{2E3A}'
                | '\u{2E3B}'
                | '\u{2E40}'
                | '\u{301C}'
                | '\u{3030}'
                | '\u{30A0}'
                | '\u{FE31}'
                | '\u{FE32}'
                | '\u{FE58}'
                | '\u{FE63}'
                | '\u{FF0D}'
    )
}

/// The inline form closed by the character just typed at `caret`, if there is
/// a valid one.
fn inline_plan(block: &Block, caret: usize, c: char) -> Option<Plan> {
    let text = block.text();
    let upto = &text[..caret];
    let run = upto.len() - upto.trim_end_matches(c).len();
    let (flag, wanted) = match (c, run) {
        ('*', 1) => (MarkFlags::ITALIC, 1),
        ('*', 2) => (MarkFlags::BOLD, 2),
        ('*', 3) => (MarkFlags::BOLD | MarkFlags::ITALIC, 3),
        ('~', 2) => (MarkFlags::STRIKE, 2),
        _ => return None,
    };
    let close = caret - wanted..caret;
    // The nearest earlier run of exactly this many delimiters.
    let earlier = &text[..close.start];
    let mut found: Option<std::ops::Range<usize>> = None;
    let mut at = earlier.len();
    while at > 0 {
        let rest = &earlier[..at];
        let trimmed = rest.trim_end_matches(c);
        let length = rest.len() - trimmed.len();
        if length == wanted {
            found = Some(trimmed.len()..at);
            break;
        }
        // Skip this run (or the character) and go on.
        let step = if length > 0 {
            length
        } else {
            rest.chars().next_back()?.len_utf8()
        };
        at -= step;
    }
    let open = found?;
    // Marker bytes never take a mark, so a form that would mark them is text.
    // An escaped marker is plain text and takes one.
    if block
        .markers()
        .iter()
        .filter(|marker| !marker.escaped)
        .any(|marker| marker.found.range.start < close.end && open.start < marker.found.range.end)
    {
        return None;
    }
    let inside = &text[open.end..close.start];
    let first = inside.chars().next()?;
    let last = inside.chars().next_back()?;
    if first.is_whitespace() || last.is_whitespace() || inside.contains(c) {
        return None;
    }
    let before_open = text[..open.start].chars().next_back();
    if before_open.is_some_and(|ch| ch == '\\' || ch.is_alphanumeric()) {
        return None;
    }
    let opener = marks::flags_before(block.marks(), open.start + c.len_utf8());
    Some(Plan::Inline {
        open,
        close,
        flag,
        opener,
    })
}

/// A few blocks of the scene, as copies, for working out the edits that
/// follow the typed character without touching the scene.
struct Scratch {
    blocks: Vec<Block>,
    /// The index in the scene of the first of `blocks`.
    offset: usize,
}

impl Scratch {
    /// The `removed` blocks from `at` with the ones next to them, and the whole
    /// run of list items at either end, so numbering reads as in the scene.
    fn around(blocks: &[Block], at: usize, removed: usize) -> Self {
        let is_list = |block: &Block| matches!(block.kind(), BlockKind::ListItem { .. });
        let mut first = at.saturating_sub(1);
        while first > 0 && is_list(&blocks[first - 1]) {
            first -= 1;
        }
        let mut end = (at + removed + 2).min(blocks.len());
        while end < blocks.len() && is_list(&blocks[end]) {
            end += 1;
        }
        let first = first.min(blocks.len());
        Self {
            blocks: blocks[first..end.max(first)].to_vec(),
            offset: first,
        }
    }

    /// Puts an edit made on the scene in the copies, and the same edit, as
    /// the scene needs it, in `edits`.
    fn push(&mut self, edits: &mut Vec<Edit>, mut edit: Edit) {
        let mut local = edit.change.clone();
        local.at -= self.offset;
        if local.apply(&mut self.blocks).is_err() {
            debug_assert!(false, "an edit made here applies to its own copies");
        }
        edit.change.at = local.at + self.offset;
        edits.push(edit);
    }

    /// Makes the edit of a draft of the copies, applies it to them and
    /// records it.
    fn finish(&mut self, edits: &mut Vec<Edit>, mut edit: Edit) {
        // `edit` is relative to the copies: apply it as it is, then move it.
        if edit.change.apply(&mut self.blocks).is_err() {
            debug_assert!(false, "an edit made here applies to its own copies");
        }
        edit.change.at += self.offset;
        edits.push(edit);
    }

    /// The flags of the character that ends at `end` of block `index`.
    fn flags_at(&self, index: usize, end: usize) -> MarkFlags {
        marks::flags_before(self.blocks[index].marks(), end)
    }

    #[allow(clippy::too_many_arguments)]
    fn replace_text(
        &mut self,
        edits: &mut Vec<Edit>,
        index: usize,
        range: std::ops::Range<usize>,
        with: &str,
        conversion: Conversion,
        dash: bool,
        typed: &mut Typed,
    ) -> Option<()> {
        let block = self.blocks.get(index)?;
        let text = block.text();
        let boundary = |at: usize| at == text.len() || floor(text, at) == at;
        if !boundary(range.start) || !boundary(range.end) {
            return None;
        }
        let first = text[range.start..].chars().next()?;
        let flags = self.flags_at(index, range.start + first.len_utf8());
        let mut draft = Draft::window(&self.blocks, index, index, false);
        let at = Point {
            index,
            byte: range.start,
        };
        let end = Point {
            index,
            byte: range.end,
        };
        let caret = replace_range(&mut draft, at, end, with, Some(flags))?;
        let edit = draft.finish(caret, caret)?;
        self.finish(edits, edit);
        typed.kinds.push(conversion);
        if dash {
            let block = &self.blocks[index];
            typed.dash = Some(DashFact {
                block: block.id,
                rev: block.rev(),
                byte: range.start + with.len(),
            });
        }
        Some(())
    }

    fn block_form(
        &mut self,
        edits: &mut Vec<Edit>,
        index: usize,
        caret: usize,
        kind: BlockKind,
        conversion: Conversion,
        typed: &mut Typed,
    ) -> Option<()> {
        let block = self.blocks.get(index)?;
        let text = block.text();
        if !text.is_char_boundary(caret) {
            return None;
        }
        let new_marks = marks::replace(text.len(), block.marks(), 0..caret, 0, MarkFlags::NONE);
        let new_text = text[caret..].to_owned();
        let mut draft = Draft::window(&self.blocks, index, index, true);
        let w = draft.at(index);
        let gone = 0..caret;
        draft.new[w].set_text_removing(new_text, new_marks, std::slice::from_ref(&gone));
        draft.new[w].set_kind(kind);
        let edit = draft.finish((w, 0), (w, 0))?;
        self.finish(edits, edit);
        typed.kinds.push(conversion);
        Some(())
    }

    #[allow(clippy::too_many_arguments)]
    fn inline_form(
        &mut self,
        edits: &mut Vec<Edit>,
        index: usize,
        open: std::ops::Range<usize>,
        close: std::ops::Range<usize>,
        flag: MarkFlags,
        opener: MarkFlags,
        typed: &mut Typed,
    ) -> Option<()> {
        let block = self.blocks.get(index)?;
        let text = block.text();
        let inside = open.end..close.start;
        let mut new_text = String::with_capacity(text.len());
        new_text.push_str(&text[..open.start]);
        new_text.push_str(&text[inside.clone()]);
        new_text.push_str(&text[close.end..]);
        let after_close =
            marks::replace(text.len(), block.marks(), close.clone(), 0, MarkFlags::NONE);
        let without_close_len = text.len() - close.len();
        let after_open = marks::replace(
            without_close_len,
            &after_close,
            open.clone(),
            0,
            MarkFlags::NONE,
        );
        let content = open.start..open.start + inside.len();
        let flagged = marks::with_flag(new_text.len(), &after_open, content.clone(), flag, true);
        let mut draft = Draft::window(&self.blocks, index, index, false);
        let w = draft.at(index);
        draft.new[w].set_text_removing(new_text, flagged, &[open.clone(), close.clone()]);
        let caret = (w, content.end);
        let edit = draft.finish(caret, caret)?;
        self.finish(edits, edit);
        typed.kinds.push(Conversion::Inline(flag));
        typed.pending = Some(opener);
        Some(())
    }

    /// The backslash at `backslash` of block `index` goes, and the marker that
    /// follows it is escaped. The caret keeps its place after the `]`.
    fn escape_marker(
        &mut self,
        edits: &mut Vec<Edit>,
        index: usize,
        backslash: usize,
        caret: usize,
        typed: &mut Typed,
    ) -> Option<()> {
        let block = self.blocks.get(index)?;
        let text = block.text();
        if text.as_bytes().get(backslash) != Some(&b'\\') {
            return None;
        }
        let mut new_text = text.to_owned();
        new_text.remove(backslash);
        let new_marks = marks::replace(
            text.len(),
            block.marks(),
            backslash..backslash + 1,
            0,
            MarkFlags::NONE,
        );
        let mut draft = Draft::window(&self.blocks, index, index, true);
        let w = draft.at(index);
        let block = &mut draft.new[w];
        let gone = backslash..backslash + 1;
        block.set_text_removing(new_text, new_marks, std::slice::from_ref(&gone));
        let mut escaped = block.escaped().to_vec();
        escaped.push(backslash);
        block.set_escaped(escaped);
        let caret = (w, caret - 1);
        let edit = draft.finish(caret, caret)?;
        self.finish(edits, edit);
        typed.kinds.push(Conversion::EscapeMarker);
        Some(())
    }

    /// The paragraph at `index` becomes a scene break; the caret goes to the
    /// start of the text block after it, or into a new empty paragraph.
    fn scene_break(
        &mut self,
        edits: &mut Vec<Edit>,
        index: usize,
        scene: &[Block],
        typed: &mut Typed,
    ) -> Option<()> {
        let mut draft = Draft::window(&self.blocks, index, index, false);
        let w = draft.at(index);
        draft.new[w].set_text(String::new(), Vec::new());
        draft.new[w].set_kind(BlockKind::SceneDivider);
        let next_is_text = draft.new.get(w + 1).is_some_and(text_kind);
        let caret = if next_is_text {
            (w + 1, 0)
        } else {
            // The copies are a few blocks of the scene; the new block needs an
            // id no block of the scene has.
            let largest = scene
                .iter()
                .filter(|block| block.id != BlockId::VIRTUAL)
                .map(|block| block.id.0)
                .max();
            let id = BlockId(
                largest
                    .unwrap_or(0)
                    .max(draft.fresh_id().0.saturating_sub(1))
                    + 1,
            );
            draft.new.insert(
                w + 1,
                Block::created(id, BlockKind::Paragraph, String::new(), Vec::new()),
            );
            (w + 1, 0)
        };
        let edit = draft.finish(caret, caret)?;
        self.finish(edits, edit);
        typed.kinds.push(Conversion::SceneBreak);
        Some(())
    }
}
