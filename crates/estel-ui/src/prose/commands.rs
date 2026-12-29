//! The formatting commands: one table that the keys and the formatting bar
//! both run, so a control and its key always do the same thing. What the
//! bar shows pressed is read here too, from the caret.

use estel_core::edit::{self, Style};
use estel_core::{BlockKind, MarkFlags};
use estel_workspace::Intent;
use gpui_kit::{App, Context};

use super::edit::point_of;
use super::view::ProseView;

/// One formatting command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Bold,
    Italic,
    Strike,
    Style(Style),
    BulletList,
    NumberedList,
    SceneBreak,
}

/// What the formatting bar shows for the caret: which formats are on, the
/// style of the block that holds the selection's head, and the kind of list
/// it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatState {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub style: Style,
    /// `Some(true)` in a numbered list, `Some(false)` in a bullet list.
    pub list: Option<bool>,
}

impl Default for FormatState {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            strike: false,
            style: Style::Body,
            list: None,
        }
    }
}

impl FormatState {
    /// Whether `command`'s control shows pressed.
    pub fn pressed(&self, command: Command) -> bool {
        match command {
            Command::Bold => self.bold,
            Command::Italic => self.italic,
            Command::Strike => self.strike,
            Command::BulletList => self.list == Some(false),
            Command::NumberedList => self.list == Some(true),
            Command::Style(_) | Command::SceneBreak => false,
        }
    }
}

impl ProseView {
    /// Runs `command` on the caret or the selection, as its key does.
    pub fn run_command(&mut self, command: Command, cx: &mut Context<Self>) {
        match command {
            Command::Bold => self.toggle_format(MarkFlags::BOLD, cx),
            Command::Italic => self.toggle_format(MarkFlags::ITALIC, cx),
            Command::Strike => self.toggle_format(MarkFlags::STRIKE, cx),
            Command::Style(style) => {
                self.reform(cx, move |blocks, selection| {
                    edit::set_style(blocks, selection, style)
                });
            }
            Command::BulletList => {
                self.reform(cx, |blocks, selection| {
                    edit::toggle_list(blocks, selection, false)
                });
            }
            Command::NumberedList => {
                self.reform(cx, |blocks, selection| {
                    edit::toggle_list(blocks, selection, true)
                });
            }
            Command::SceneBreak => {
                self.reform(cx, edit::insert_scene_break);
            }
        }
    }

    /// A command that changes blocks: one step, nothing while a marker's
    /// bracketed text is open for editing (no key acts there either).
    fn reform(
        &mut self,
        cx: &mut Context<Self>,
        make: impl FnOnce(&[estel_core::Block], edit::Selection) -> Option<edit::Edit>,
    ) {
        self.begin_action(cx);
        if self.editing(cx).is_some() {
            return;
        }
        self.caret_moved(cx);
        self.run_edit(Intent::Atomic, cx, make);
        self.session.update(cx, |session, _| session.close_group());
    }

    /// What the formatting bar shows for the caret now.
    pub fn format_state(&self, cx: &App) -> FormatState {
        let Some(selection) = self.caret.selection else {
            return FormatState::default();
        };
        let session = self.session.read(cx);
        let Some(open) = session.store().get(selection.head.doc) else {
            return FormatState::default();
        };
        let blocks = &open.doc.blocks;
        let Some(head) = point_of(blocks, &selection.head) else {
            return FormatState::default();
        };
        let kind = blocks.get(head.index).map(|block| block.kind());
        let list = match kind {
            Some(BlockKind::ListItem { ordered, .. }) => Some(ordered),
            _ => None,
        };
        let style = kind.map_or(Style::Body, Style::of);
        let marking = self.editing(cx).is_none();
        let flags = if selection.is_empty() || selection.anchor.doc != selection.head.doc {
            if !marking || !selection.is_empty() {
                None
            } else {
                self.pending_flags().or_else(|| {
                    blocks
                        .get(head.index)
                        .filter(|block| {
                            !matches!(
                                block.kind(),
                                BlockKind::SceneDivider | BlockKind::RawPassthrough
                            )
                        })
                        .map(|block| edit::flags_before(block, head.byte))
                })
            }
        } else {
            let anchor = point_of(blocks, &selection.anchor);
            anchor.and_then(|anchor| {
                if !marking {
                    return None;
                }
                let core = edit::Selection { anchor, head };
                let mut flags = MarkFlags::NONE;
                for flag in [MarkFlags::BOLD, MarkFlags::ITALIC, MarkFlags::STRIKE] {
                    if edit::selection_has(blocks, core, flag) {
                        flags = flags.with(flag);
                    }
                }
                Some(flags)
            })
        };
        let flags = flags.unwrap_or(MarkFlags::NONE);
        FormatState {
            bold: flags.contains(MarkFlags::BOLD),
            italic: flags.contains(MarkFlags::ITALIC),
            strike: flags.contains(MarkFlags::STRIKE),
            style,
            list,
        }
    }
}

impl ProseView {
    /// How many words the selection holds by the one counting rule (markers
    /// left out, also where the selection cuts one); `None` for a caret.
    pub fn selection_words(&self, cx: &App) -> Option<usize> {
        let selection = self.caret.selection?;
        if selection.is_empty() {
            return None;
        }
        let store = self.session.read(cx).store();
        let slots = self.page.slots();
        let slot_of = |doc| slots.iter().position(|slot| slot.doc == doc);
        let point =
            |place: &super::place::Place| point_of(&store.get(place.doc)?.doc.blocks, place);
        let anchor = (slot_of(selection.anchor.doc)?, point(&selection.anchor)?);
        let head = (slot_of(selection.head.doc)?, point(&selection.head)?);
        let key = |(slot, at): &(usize, edit::Point)| (*slot, at.index, at.byte);
        let (start, end) = if key(&anchor) <= key(&head) {
            (anchor, head)
        } else {
            (head, anchor)
        };
        let mut count = 0;
        for (slot, scene) in slots.iter().enumerate().take(end.0 + 1).skip(start.0) {
            let open = store.get(scene.doc)?;
            if slot != start.0 && slot != end.0 {
                count += open.words;
                continue;
            }
            let blocks = &open.doc.blocks;
            let from = if slot == start.0 {
                start.1
            } else {
                edit::Point { index: 0, byte: 0 }
            };
            let to = if slot == end.0 {
                end.1
            } else {
                let last = blocks.len().saturating_sub(1);
                edit::Point {
                    index: last,
                    byte: blocks.get(last).map_or(0, |block| block.text().len()),
                }
            };
            for (index, block) in blocks
                .iter()
                .enumerate()
                .take(to.index + 1)
                .skip(from.index)
            {
                if block.kind() == BlockKind::SceneDivider {
                    continue;
                }
                let low = if index == from.index { from.byte } else { 0 };
                let high = if index == to.index {
                    to.byte
                } else {
                    block.text().len()
                };
                if low < high {
                    count += estel_core::marker::words_in(block.text(), block.escaped(), low..high);
                }
            }
        }
        Some(count)
    }

    /// The scene the breadcrumb and the status bar speak of: the caret's,
    /// or the one at the top of the view while the page has no caret.
    pub fn current_doc(&self) -> Option<estel_workspace::DocId> {
        self.caret_doc().or_else(|| {
            let (slot, _) = self.page.anchor()?;
            Some(self.page.slots().get(slot)?.doc)
        })
    }

    /// Puts the top of the view `top` pixels below the top of the page.
    pub fn scroll_to(&mut self, top: f64, cx: &mut Context<Self>) {
        self.page.scroll_to(top);
        cx.notify();
    }
}
