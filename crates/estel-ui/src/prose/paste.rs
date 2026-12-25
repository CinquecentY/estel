//! `Ctrl+V` and `Ctrl+Shift+V`: what the clipboard holds goes in at the caret
//! as one step. The blocks are made by `estel-core`; this reads the clipboard
//! and decides which of its flavours is pasted.

use estel_core::edit::{self, Point};
use estel_core::paste::{self, PasteSource, Tidy};
use estel_workspace::Intent;
use gpui_kit::Context;

use super::view::ProseView;
use crate::ClipboardGlobal;

/// HTML over this is not read; the plain text is pasted.
const MAX_HTML_BYTES: usize = 16 * 1024 * 1024;

impl ProseView {
    /// `Ctrl+V`: the HTML of the clipboard when it holds text to show, else
    /// its plain text, tidied as typed text is when Smart Typography is on.
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        self.paste_from_clipboard(false, cx);
    }

    /// `Ctrl+Shift+V`: the plain text of the clipboard, as it is. The HTML
    /// flavour is not read and nothing is tidied. A clipboard with no plain
    /// text pastes nothing.
    pub fn paste_as_plain_text(&mut self, cx: &mut Context<Self>) {
        self.paste_from_clipboard(true, cx);
    }

    fn paste_from_clipboard(&mut self, plain_only: bool, cx: &mut Context<Self>) {
        // An open composition ends first, and the em dash just made is no
        // longer the thing before the caret.
        self.begin_key_action(cx);
        let Some(clipboard) = cx.try_global::<ClipboardGlobal>().map(|g| g.0.clone()) else {
            return;
        };
        let read = match clipboard.read() {
            Ok(read) => read,
            Err(error) => {
                eprintln!("estel: {error}");
                return;
            }
        };
        let tidied = self.smart_typography && !plain_only;
        let verbatim_of = |blocks: &[estel_core::Block]| match &read.text {
            Some(text) => paste::for_raw(text),
            None => paste::text_of(blocks),
        };
        self.run_edit(Intent::Atomic, cx, |blocks, selection| {
            let start = selection.start();
            let tidy = if tidied {
                Tidy::On {
                    before: edit::char_before(
                        blocks,
                        Point {
                            index: start.index,
                            byte: start.byte,
                        },
                    ),
                }
            } else {
                Tidy::Off
            };
            // The page's own HTML wins unless it holds nothing to show.
            let rich = read
                .html
                .as_deref()
                .filter(|html| !plain_only && html.len() <= MAX_HTML_BYTES)
                .map(|html| paste::blocks(PasteSource::Html(html), tidy))
                .filter(|blocks| !blocks.is_empty());
            let pasted = match rich {
                Some(blocks) => blocks,
                None => {
                    let text = read.text.as_deref()?;
                    paste::blocks(PasteSource::Plain(text), tidy)
                }
            };
            if pasted.is_empty() {
                return None;
            }
            let verbatim = verbatim_of(&pasted);
            edit::paste(blocks, selection, &pasted, &verbatim)
        });
    }
}
