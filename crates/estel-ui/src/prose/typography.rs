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

/// Where a spacing value comes from, so a value that comes from nowhere can
/// be found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The 4 px grid; the value must be one of [`GRID`].
    Grid,
    /// A derived value of the typography table (a size times a factor).
    Table,
    /// A measure the design gives for the screen.
    Design,
}

/// The values the 4 px grid allows.
pub const GRID: [f32; 7] = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0];

macro_rules! typography {
    ($($field:ident: $value:expr,)*) => {
        /// The typography table. Sizes are logical pixels, `*_line` and
        /// `*_em` are factors of a font size, weights are CSS weights.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Typography {
            $(pub $field: f32,)*
        }

        impl Typography {
            /// The values the program uses.
            pub const STANDARD: Typography = Typography { $($field: $value,)* };

            /// Every field with its name and value. The hash walks this, so a
            /// field added to the table is hashed without anyone remembering.
            pub fn entries(&self) -> Vec<(&'static str, f32)> {
                vec![$((stringify!($field), self.$field),)*]
            }
        }
    };
}

typography! {
    // Body text
    body_size: 16.5,
    body_weight: 400.0,
    body_line: 1.75,
    paragraph_gap_web_em: 0.85,
    paragraph_gap_book_em: 0.25,
    book_indent_em: 1.5,
    // Headings
    heading_weight: 700.0,
    heading_line: 1.35,
    heading_above_em: 1.4,
    heading_below_em: 0.5,
    h1_size: 24.0,
    h2_size: 20.0,
    h3_size: 17.5,
    strike_width: 1.0,
    // Quotes
    quote_size: 16.0,
    quote_line: 1.70,
    quote_rule_width: 2.0,
    quote_padding: 16.0,
    // Lists
    list_gap_em: 0.3,
    list_indent_em: 1.5,
    list_marker_gap_em: 0.5,
    // Raw blocks
    raw_size: 13.5,
    raw_line: 1.75,
    // The page
    pane_padding: 40.0,
    column_chars: 66.0,
    focus_ring_width: 2.0,
    // The line between scenes
    divider_margin_above: 4.0,
    divider_margin_below: 20.0,
    divider_line_width: 1.0,
    divider_padding: 4.0,
    divider_content_min: 20.0,
    divider_title_size: 12.0,
    divider_title_weight: 500.0,
}

impl Typography {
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

    /// A number that changes when any value of the table, the paragraph style
    /// or the theme changes. A laid-out block carries the colours of its
    /// theme, so the theme is part of it.
    pub fn hash(&self, style: ParagraphStyle, theme: ThemeName) -> u64 {
        let mut hasher = DefaultHasher::new();
        for (name, value) in self.entries() {
            name.hash(&mut hasher);
            value.to_bits().hash(&mut hasher);
        }
        style.hash(&mut hasher);
        theme.hash(&mut hasher);
        hasher.finish()
    }

    /// The spacing values in pixels, by name and where they come from.
    pub fn spacing(&self) -> Vec<(&'static str, f32, Source)> {
        vec![
            ("pane_padding", self.pane_padding, Source::Design),
            ("quote_rule_width", self.quote_rule_width, Source::Design),
            ("quote_padding", self.quote_padding, Source::Grid),
            ("quote_text_x", self.quote_text_x(), Source::Design),
            ("focus_ring_width", self.focus_ring_width, Source::Design),
            (
                "divider_margin_above",
                self.divider_margin_above,
                Source::Grid,
            ),
            (
                "divider_margin_below",
                self.divider_margin_below,
                Source::Grid,
            ),
            (
                "divider_line_width",
                self.divider_line_width,
                Source::Design,
            ),
            ("divider_padding", self.divider_padding, Source::Grid),
            (
                "divider_content_min",
                self.divider_content_min,
                Source::Grid,
            ),
            (
                "paragraph_gap_web",
                self.paragraph_gap(ParagraphStyle::WebSerialBlock),
                Source::Table,
            ),
            (
                "paragraph_gap_book",
                self.paragraph_gap(ParagraphStyle::BookIndent),
                Source::Table,
            ),
            ("book_indent", self.book_indent(), Source::Table),
            ("list_item_gap", self.list_item_gap(), Source::Design),
            ("list_text_x", self.list_text_x(0), Source::Table),
            ("list_marker_gap", self.list_marker_gap(), Source::Table),
            ("h1_above", self.heading_above(1), Source::Table),
            ("h1_below", self.heading_below(1), Source::Table),
            ("h2_above", self.heading_above(2), Source::Table),
            ("h2_below", self.heading_below(2), Source::Table),
            ("h3_above", self.heading_above(3), Source::Table),
            ("h3_below", self.heading_below(3), Source::Table),
        ]
    }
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
    fn every_grid_spacing_is_on_the_grid_and_the_others_are_named() {
        let spacing = T.spacing();
        for (name, value, source) in &spacing {
            if *source == Source::Grid {
                assert!(GRID.contains(value), "{name} = {value} is not on the grid");
            }
        }
        let mut others: Vec<&str> = spacing
            .iter()
            .filter(|(_, _, source)| *source != Source::Grid)
            .map(|(name, _, _)| *name)
            .collect();
        others.sort_unstable();
        assert_eq!(
            others,
            [
                "book_indent",
                "divider_line_width",
                "focus_ring_width",
                "h1_above",
                "h1_below",
                "h2_above",
                "h2_below",
                "h3_above",
                "h3_below",
                "list_item_gap",
                "list_marker_gap",
                "list_text_x",
                "pane_padding",
                "paragraph_gap_book",
                "paragraph_gap_web",
                "quote_rule_width",
                "quote_text_x",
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
            let (name, _) = T.entries()[index];
            match name {
                "body_size" => copy.body_size += 0.5,
                "body_weight" => copy.body_weight += 100.0,
                "body_line" => copy.body_line += 0.05,
                "paragraph_gap_web_em" => copy.paragraph_gap_web_em += 0.05,
                "paragraph_gap_book_em" => copy.paragraph_gap_book_em += 0.05,
                "book_indent_em" => copy.book_indent_em += 0.5,
                "strike_width" => copy.strike_width += 1.0,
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
}
