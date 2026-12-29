//! The prose page: wrapping, layout, the window and scrolling. One test
//! program, so the helpers that shape real text are shared.

mod anchor_property;
mod blink;
mod caret;
mod clipboard;
mod common;
mod edit;
mod edited_text;
mod expanded;
mod first_glyph_off_the_edge;
mod flow;
mod frame;
mod generated;
mod geometry;
#[cfg(feature = "driver")]
mod idle;
mod ime;
mod keys;
mod layout;
mod linux_lists;
mod nav;
mod openings;
mod orders;
mod overlays;
mod page;
mod paint;
mod paste;
mod pins;
mod places;
mod pointer;
mod scroll;
mod selection;
mod silent_offsets;
mod strike;
mod title_bar;
mod typed;
mod walk;
mod window;
mod wrap;
