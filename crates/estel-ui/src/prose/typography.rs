//! Every number that sets how prose looks and sits: sizes, weights, line
//! heights, margins, the column and the padding around it. The rest of the
//! prose code reads these and never writes a pixel value of its own.

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::theme::ThemeName;

/// How paragraphs follow each other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ParagraphStyle {
    /// A gap between paragraphs and no indent, like text on the web.
    #[default]
    WebSerialBlock,
    /// An indent on the first row of every paragraph and almost no gap, like
    /// a printed book.
    BookIndent,
}

impl ParagraphStyle {
    pub const ALL: [ParagraphStyle; 2] = [Self::WebSerialBlock, Self::BookIndent];

    /// The name used on the command line: `web-serial` or `book-indent`.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::WebSerialBlock => "web-serial",
            Self::BookIndent => "book-indent",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.slug() == slug)
    }
}

/// What kind of number a field of the table is, so a number that comes from
/// nowhere can be found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A pixel measure on the 4 px grid; the value must be one of [`GRID`].
    Grid,
    /// A pixel measure the design gives for the screen, off the grid.
    Design,
    /// Part of the type scale: a size, a weight, a factor of a size or a
    /// count of characters.
    Scale,
}

/// The values the 4 px grid allows.
pub const GRID: [f32; 7] = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0];

macro_rules! typography {
    ($($field:ident: $value:expr, $source:ident,)*) => {
        /// The typography table. Sizes are logical pixels, `*_line` and
        /// `*_em` are factors of a font size, weights are CSS weights.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Typography {
            $(pub $field: f32,)*
        }

        impl Typography {
    /// A thin line of `logical` pixels on a screen of `scale`, in logical
    /// pixels that come to whole device pixels: rounded down, never below one
    /// device pixel, as every other thin line of the page is.
    pub fn thin_line(logical: f32, scale: f32) -> f32 {
        (logical * scale).floor().max(1.0) / scale
    }

            /// The values the program uses.
            pub const STANDARD: Typography = Typography { $($field: $value,)* };

            /// Every field with its name, value and where it comes from. The
            /// hash walks this, so a field added to the table is hashed
            /// without anyone remembering.
            pub fn entries(&self) -> Vec<(&'static str, f32, Source)> {
                vec![$((stringify!($field), self.$field, Source::$source),)*]
            }
        }
    };
}

typography! {
    // Body text
    body_size: 16.5, Scale,
    body_weight: 400.0, Scale,
    body_line: 1.75, Scale,
    paragraph_gap_web_em: 0.85, Scale,
    paragraph_gap_book_em: 0.25, Scale,
    book_indent_em: 1.5, Scale,
    // Headings
    heading_weight: 700.0, Scale,
    bold_weight: 700.0, Scale,
    heading_line: 1.35, Scale,
    heading_above_em: 1.4, Scale,
    heading_below_em: 0.5, Scale,
    h1_size: 24.0, Scale,
    h2_size: 20.0, Scale,
    h3_size: 17.5, Scale,
    strike_width: 1.0, Design,
    // Quotes
    quote_size: 16.0, Scale,
    quote_line: 1.70, Scale,
    quote_rule_width: 2.0, Design,
    quote_padding: 16.0, Grid,
    // Lists
    list_gap_em: 0.3, Scale,
    list_indent_em: 1.5, Scale,
    list_marker_gap_em: 0.5, Scale,
    // Raw blocks
    raw_size: 13.5, Scale,
    raw_weight: 400.0, Scale,
    raw_line: 1.75, Scale,
    // The page
    pane_padding: 40.0, Design,
    column_chars: 66.0, Scale,
    column_min: 1.0, Design,
    focus_ring_width: 2.0, Design,
    // The line between scenes
    divider_margin_above: 4.0, Grid,
    divider_margin_below: 20.0, Grid,
    divider_line_width: 1.0, Design,
    divider_padding: 4.0, Grid,
    divider_content_min: 20.0, Grid,
    divider_title_size: 12.0, Scale,
    divider_title_weight: 500.0, Scale,
    // The caret
    caret_width: 1.5, Design,
    caret_height_em: 1.15, Scale,
    caret_above_baseline_em: 0.95, Scale,
    caret_below_baseline_em: 0.2, Scale,
    caret_blink_s: 1.06, Scale,
    caret_margin_lines: 1.0, Scale,
    // The text an input method is still composing
    composition_underline_width: 1.0, Design,
    composition_underline_offset_em: 0.1, Scale,
}

impl Typography {
    /// The table for the writer's three settings: the body's font size and
    /// line height, and the column in characters. The text inside a scene
    /// keeps its proportions to the body: headings, quotes and raw blocks
    /// grow and shrink with the body size, so a heading is never smaller
    /// than the body, and quote and raw lines keep their ratio to the body's
    /// line height. The headings' line height and everything else stay as
    /// the standard table has them; gaps given in em follow by themselves.
    pub fn from_settings(body_size: f32, body_line: f32, column_chars: f32) -> Self {
        let standard = Self::STANDARD;
        let size = body_size / standard.body_size;
        let line = body_line / standard.body_line;
        Self {
            body_size,
            body_line,
            column_chars,
            h1_size: standard.h1_size * size,
            h2_size: standard.h2_size * size,
            h3_size: standard.h3_size * size,
            quote_size: standard.quote_size * size,
            quote_line: standard.quote_line * line,
            raw_size: standard.raw_size * size,
            raw_line: standard.raw_line * line,
            ..standard
        }
    }

    pub fn paragraph_gap(&self, style: ParagraphStyle) -> f32 {
        let em = match style {
            ParagraphStyle::WebSerialBlock => self.paragraph_gap_web_em,
            ParagraphStyle::BookIndent => self.paragraph_gap_book_em,
        };
        self.body_size * em
    }

    pub fn body_line_height(&self) -> f32 {
        self.body_size * self.body_line
    }

    pub fn book_indent(&self) -> f32 {
        self.body_size * self.book_indent_em
    }

    pub fn heading_size(&self, level: u8) -> f32 {
        match level {
            0 | 1 => self.h1_size,
            2 => self.h2_size,
            _ => self.h3_size,
        }
    }

    pub fn heading_line_height(&self, level: u8) -> f32 {
        self.heading_size(level) * self.heading_line
    }

    pub fn heading_above(&self, level: u8) -> f32 {
        self.heading_size(level) * self.heading_above_em
    }

    pub fn heading_below(&self, level: u8) -> f32 {
        self.heading_size(level) * self.heading_below_em
    }

    pub fn quote_line_height(&self) -> f32 {
        self.quote_size * self.quote_line
    }

    /// Where a quote's text starts: after its rule and the padding that
    /// follows the rule.
    pub fn quote_text_x(&self) -> f32 {
        self.quote_rule_width + self.quote_padding
    }

    pub fn list_item_gap(&self) -> f32 {
        self.body_size * self.list_gap_em
    }

    pub fn list_text_x(&self, depth: u8) -> f32 {
        self.body_size * self.list_indent_em * (f32::from(depth) + 1.0)
    }

    pub fn list_marker_gap(&self) -> f32 {
        self.body_size * self.list_marker_gap_em
    }

    pub fn raw_line_height(&self) -> f32 {
        self.raw_size * self.raw_line
    }

    /// The full height of the line between scenes, lines and padding included.
    pub fn divider_height(&self) -> f32 {
        2.0 * self.divider_line_width + 2.0 * self.divider_padding + self.divider_content_min
    }

    /// How long the caret stays shown, and then hidden, in milliseconds: half
    /// its blinking period.
    pub fn caret_phase_millis(&self) -> u64 {
        (self.caret_blink_s * 500.0).round() as u64
    }

    /// How much room the caret keeps between its row and the edge of the pane
    /// when a key moves it, in logical pixels.
    pub fn caret_margin(&self) -> f32 {
        self.body_line_height() * self.caret_margin_lines
    }

    /// A number that changes when any value of the table, the paragraph style
    /// or the theme changes. A laid-out block carries the colours of its
    /// theme, so the theme is part of it.
    pub fn hash(&self, style: ParagraphStyle, theme: ThemeName) -> u64 {
        let mut hasher = DefaultHasher::new();
        for (name, value, _) in self.entries() {
            name.hash(&mut hasher);
            value.to_bits().hash(&mut hasher);
        }
        style.hash(&mut hasher);
        theme.hash(&mut hasher);
        hasher.finish()
    }
}

/// The outline of the pen nib on a bar of width 2 and a box of height 16: each
/// point is a place along the bar's width (0 to 2) and down from its top.
pub const NIB_RIGHT: [(f32, f32); 6] = [
    (0.0, 0.0),
    (2.0, 0.0),
    (2.0, 9.5),
    (2.45, 11.5),
    (1.0, 16.0),
    (0.0, 13.0),
];
pub const NIB_LEFT: [(f32, f32); 6] = [
    (0.0, 0.0),
    (2.0, 0.0),
    (2.0, 13.0),
    (1.0, 16.0),
    (-0.45, 11.5),
    (0.0, 9.5),
];

/// The openings of a page: the story's, an arc's and a chapter's.
pub mod opening {
    /// The family of the openings' titles.
    pub const DISPLAY_FONT: &str = "Fraunces 72pt";

    /// The label of an arc or a chapter: Inter 11 px, 600, tracked 0.14em.
    pub const LABEL_SIZE: f32 = 11.0;
    pub const LABEL_WEIGHT: f32 = 600.0;
    /// The weight of every opening's title.
    pub const TITLE_WEIGHT: f32 = 400.0;
    pub const LABEL_TRACKING_EM: f32 = 0.14;

    /// The story opening: the title in Fraunces 64/1.1 tracked -0.015em, the
    /// 40 px mark 18 px below it, 72 px of space above and below.
    pub const STORY_TITLE_SIZE: f32 = 64.0;
    pub const STORY_TITLE_LINE: f32 = 1.1;
    pub const STORY_TITLE_TRACKING_EM: f32 = -0.015;
    pub const STORY_MARK_SIZE: f32 = 40.0;
    pub const STORY_MARK_GAP: f32 = 18.0;
    pub const STORY_SPACE_ABOVE: f32 = 72.0;
    pub const STORY_SPACE_BELOW: f32 = 72.0;

    /// The arc opening: the label in a 16 px row on a 1 px hairline that stays
    /// 20 px clear of it, the title in Fraunces 44/1.15 tracked -0.01em 18 px
    /// below, 88 px of space above and 72 px below.
    pub const ARC_LABEL_LINE: f32 = 16.0;
    pub const ARC_RULE_WIDTH: f32 = 1.0;
    pub const ARC_RULE_CLEAR: f32 = 20.0;
    pub const ARC_TITLE_SIZE: f32 = 44.0;
    pub const ARC_TITLE_LINE: f32 = 1.15;
    pub const ARC_TITLE_TRACKING_EM: f32 = -0.01;
    pub const ARC_TITLE_GAP: f32 = 18.0;
    pub const ARC_SPACE_ABOVE: f32 = 88.0;
    pub const ARC_SPACE_BELOW: f32 = 72.0;

    /// The chapter opening: the title in Fraunces 30/1.2 tracked -0.01em, 4 px
    /// under the label and 22 px above the prose, left-aligned.
    pub const CHAPTER_TITLE_SIZE: f32 = 30.0;
    pub const CHAPTER_TITLE_LINE: f32 = 1.2;
    pub const CHAPTER_TITLE_TRACKING_EM: f32 = -0.01;
    pub const CHAPTER_TITLE_GAP: f32 = 4.0;
    pub const CHAPTER_SPACE_BELOW: f32 = 22.0;
    /// The space above a chapter opening that follows the text of the scene
    /// before it.
    pub const CHAPTER_OPENING_SPACE_ABOVE: f32 = 72.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Typography = Typography::STANDARD;

    fn near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "{actual} is not {expected}"
        );
    }

    #[test]
    fn the_derived_values_are_the_ones_the_design_gives() {
        near(T.body_line_height(), 28.875);
        near(T.paragraph_gap(ParagraphStyle::WebSerialBlock), 14.025);
        near(T.paragraph_gap(ParagraphStyle::BookIndent), 4.125);
        near(T.book_indent(), 24.75);
        near(T.heading_line_height(1), 32.4);
        near(T.heading_line_height(2), 27.0);
        near(T.heading_line_height(3), 23.625);
        near(T.heading_above(1), 33.6);
        near(T.heading_below(1), 12.0);
        near(T.heading_above(2), 28.0);
        near(T.heading_below(2), 10.0);
        near(T.heading_above(3), 24.5);
        near(T.heading_below(3), 8.75);
        near(T.quote_line_height(), 27.2);
        near(T.quote_text_x(), 18.0);
        near(T.list_item_gap(), 4.95);
        near(T.list_text_x(0), 24.75);
        near(T.list_text_x(1), 49.5);
        near(T.list_text_x(2), 74.25);
        near(T.list_marker_gap(), 8.25);
        near(T.raw_line_height(), 23.625);
        near(T.divider_height(), 30.0);
    }

    #[test]
    fn the_composition_underline_is_as_thin_as_a_strike_and_a_tenth_of_an_em_below_the_baseline() {
        assert_eq!(T.composition_underline_width, T.strike_width);
        assert_eq!(T.composition_underline_offset_em, 0.1);
    }

    #[test]
    fn the_caret_numbers_are_the_ones_the_design_gives() {
        assert_eq!(T.caret_width, 1.5);
        assert_eq!(T.caret_height_em, 1.15);
        assert_eq!(T.caret_above_baseline_em, 0.95);
        assert_eq!(T.caret_below_baseline_em, 0.2);
        assert_eq!(T.caret_blink_s, 1.06);
        assert_eq!(T.caret_margin_lines, 1.0);
        assert_eq!(T.caret_phase_millis(), 530);
        near(T.caret_margin(), T.body_line_height());
    }

    fn named(source: Source) -> Vec<&'static str> {
        T.entries()
            .into_iter()
            .filter(|&(_, _, of)| of == source)
            .map(|(name, _, _)| name)
            .collect()
    }

    #[test]
    fn every_grid_measure_is_on_the_grid_and_the_others_are_named() {
        for (name, value, source) in T.entries() {
            if source == Source::Grid {
                assert!(GRID.contains(&value), "{name} = {value} is not on the grid");
            }
        }
        assert_eq!(
            named(Source::Grid),
            [
                "quote_padding",
                "divider_margin_above",
                "divider_margin_below",
                "divider_padding",
                "divider_content_min",
            ]
        );
        // A pixel measure off the grid has to be on this list, which is to be
        // read whenever a name is added to it.
        assert_eq!(
            named(Source::Design),
            [
                "strike_width",
                "quote_rule_width",
                "pane_padding",
                "column_min",
                "focus_ring_width",
                "divider_line_width",
                "caret_width",
                "composition_underline_width",
            ]
        );
    }

    #[test]
    fn the_hash_changes_with_every_value_the_style_and_the_theme() {
        let base = T.hash(ParagraphStyle::WebSerialBlock, ThemeName::SlateDark);
        assert_eq!(
            base,
            T.hash(ParagraphStyle::WebSerialBlock, ThemeName::SlateDark)
        );
        assert_ne!(
            base,
            T.hash(ParagraphStyle::BookIndent, ThemeName::SlateDark)
        );
        assert_ne!(
            base,
            T.hash(ParagraphStyle::WebSerialBlock, ThemeName::WarmLight)
        );
        // One constant of a copy changed, whichever it is.
        let count = T.entries().len();
        for index in 0..count {
            let mut copy = T;
            let (name, _, _) = T.entries()[index];
            match name {
                "body_size" => copy.body_size += 0.5,
                "body_weight" => copy.body_weight += 100.0,
                "body_line" => copy.body_line += 0.05,
                "paragraph_gap_web_em" => copy.paragraph_gap_web_em += 0.05,
                "paragraph_gap_book_em" => copy.paragraph_gap_book_em += 0.05,
                "book_indent_em" => copy.book_indent_em += 0.5,
                "strike_width" => copy.strike_width += 1.0,
                "bold_weight" => copy.bold_weight += 100.0,
                "raw_weight" => copy.raw_weight += 100.0,
                "column_min" => copy.column_min += 1.0,
                "heading_weight" => copy.heading_weight += 100.0,
                "heading_line" => copy.heading_line += 0.05,
                "heading_above_em" => copy.heading_above_em += 0.1,
                "heading_below_em" => copy.heading_below_em += 0.1,
                "h1_size" => copy.h1_size += 1.0,
                "h2_size" => copy.h2_size += 1.0,
                "h3_size" => copy.h3_size += 1.0,
                "quote_size" => copy.quote_size += 1.0,
                "quote_line" => copy.quote_line += 0.05,
                "quote_rule_width" => copy.quote_rule_width += 1.0,
                "quote_padding" => copy.quote_padding += 1.0,
                "list_gap_em" => copy.list_gap_em += 0.1,
                "list_indent_em" => copy.list_indent_em += 0.5,
                "list_marker_gap_em" => copy.list_marker_gap_em += 0.1,
                "raw_size" => copy.raw_size += 1.0,
                "raw_line" => copy.raw_line += 0.05,
                "pane_padding" => copy.pane_padding += 4.0,
                "column_chars" => copy.column_chars += 1.0,
                "focus_ring_width" => copy.focus_ring_width += 1.0,
                "divider_margin_above" => copy.divider_margin_above += 4.0,
                "divider_margin_below" => copy.divider_margin_below += 4.0,
                "divider_line_width" => copy.divider_line_width += 1.0,
                "divider_padding" => copy.divider_padding += 4.0,
                "divider_content_min" => copy.divider_content_min += 4.0,
                "divider_title_size" => copy.divider_title_size += 1.0,
                "divider_title_weight" => copy.divider_title_weight += 100.0,
                "caret_width" => copy.caret_width += 0.5,
                "caret_height_em" => copy.caret_height_em += 0.05,
                "caret_above_baseline_em" => copy.caret_above_baseline_em += 0.05,
                "caret_below_baseline_em" => copy.caret_below_baseline_em += 0.05,
                "caret_blink_s" => copy.caret_blink_s += 0.1,
                "caret_margin_lines" => copy.caret_margin_lines += 1.0,
                "composition_underline_width" => copy.composition_underline_width += 1.0,
                "composition_underline_offset_em" => copy.composition_underline_offset_em += 0.05,
                other => panic!("{other} is in the table but this test does not know it"),
            }
            assert_ne!(
                base,
                copy.hash(ParagraphStyle::WebSerialBlock, ThemeName::SlateDark),
                "changing {name} did not change the hash"
            );
        }
    }

    #[test]
    fn a_style_is_found_by_its_command_line_name() {
        assert_eq!(
            ParagraphStyle::from_slug("web-serial"),
            Some(ParagraphStyle::WebSerialBlock)
        );
        assert_eq!(
            ParagraphStyle::from_slug("book-indent"),
            Some(ParagraphStyle::BookIndent)
        );
        assert_eq!(ParagraphStyle::from_slug("block"), None);
        assert_eq!(ParagraphStyle::default(), ParagraphStyle::WebSerialBlock);
    }
    /// The one function that turns the three settings into the table, at
    /// the limits and the defaults of each.
    #[test]
    fn the_settings_scale_the_text_of_a_scene_and_nothing_around_it() {
        assert_eq!(Typography::from_settings(16.5, 1.75, 66.0), T);
        for size in [12.0_f32, 16.5, 28.0] {
            for line in [1.2_f32, 1.75, 2.4] {
                for column in [45.0_f32, 66.0, 90.0] {
                    let t = Typography::from_settings(size, line, column);
                    let k = size / 16.5;
                    near(t.body_size, size);
                    near(t.body_line_height(), size * line);
                    near(t.column_chars, column);
                    near(t.h1_size, 24.0 * k);
                    near(t.h2_size, 20.0 * k);
                    near(t.h3_size, 17.5 * k);
                    assert!(t.h3_size > t.body_size, "a heading stays above the body");
                    near(t.quote_size, 16.0 * k);
                    near(t.raw_size, 13.5 * k);
                    near(t.quote_line, 1.70 * line / 1.75);
                    near(t.raw_line, line);
                    near(t.heading_line, 1.35);
                    near(t.paragraph_gap(ParagraphStyle::WebSerialBlock), size * 0.85);
                    near(t.book_indent(), size * 1.5);
                    // The page around the text stays as it is.
                    for (name, value, _) in t.entries() {
                        let scaled = [
                            "body_size",
                            "body_line",
                            "column_chars",
                            "h1_size",
                            "h2_size",
                            "h3_size",
                            "quote_size",
                            "quote_line",
                            "raw_size",
                            "raw_line",
                        ];
                        if !scaled.contains(&name) {
                            let standard = T.entries().into_iter().find(|e| e.0 == name).unwrap();
                            near(value, standard.1);
                        }
                    }
                }
            }
        }
        // Openings and the line between scenes do not read the table.
        near(opening::STORY_TITLE_SIZE, 64.0);
        near(T.divider_title_size, 12.0);
    }
}
