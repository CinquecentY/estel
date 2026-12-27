//! What the program is told on the command line.

use std::path::PathBuf;

use crate::prose::typography::ParagraphStyle;
use crate::theme::ThemeName;

/// The theme and paragraph style to start in and the folder to open.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Slate Dark unless `--theme` names another.
    pub theme: ThemeName,
    /// Web-Serial Block unless `--paragraph-style` names another.
    pub paragraph_style: ParagraphStyle,
    /// A folder whose `.md` files are opened. Without one a sample is used.
    pub folder: Option<PathBuf>,
    /// Things about the arguments that were not understood, one line each.
    pub problems: Vec<String>,
}

/// The value of `--name value` or `--name=value`: `None` when `arg` is not
/// this option, `Some(None)` when the value is missing.
fn value_of(
    arg: &str,
    name: &str,
    rest: &mut impl Iterator<Item = String>,
) -> Option<Option<String>> {
    if arg == name {
        Some(rest.next())
    } else {
        arg.strip_prefix(name)
            .and_then(|tail| tail.strip_prefix('='))
            .map(|value| Some(value.to_owned()))
    }
}

impl Options {
    /// Reads the arguments after the program's name: `--theme <name>` or
    /// `--theme=<name>` and `--paragraph-style <name>` or
    /// `--paragraph-style=<name>` (the last one of each counts), and at most
    /// one folder. A name that is missing or unknown means the default.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if let Some(value) = value_of(&arg, "--theme", &mut args) {
                options.theme = match value {
                    None => {
                        options
                            .problems
                            .push("--theme needs a name; using slate-dark".into());
                        ThemeName::default()
                    }
                    Some(value) => ThemeName::from_slug(&value).unwrap_or_else(|| {
                        options
                            .problems
                            .push(format!("unknown theme {value:?}; using slate-dark"));
                        ThemeName::default()
                    }),
                };
            } else if let Some(value) = value_of(&arg, "--paragraph-style", &mut args) {
                options.paragraph_style = match value {
                    None => {
                        options
                            .problems
                            .push("--paragraph-style needs a name; using web-serial".into());
                        ParagraphStyle::default()
                    }
                    Some(value) => ParagraphStyle::from_slug(&value).unwrap_or_else(|| {
                        options.problems.push(format!(
                            "unknown paragraph style {value:?}; using web-serial"
                        ));
                        ParagraphStyle::default()
                    }),
                };
            } else if arg.starts_with("--") {
                options.problems.push(format!("unknown option {arg:?}"));
            } else if options.folder.is_none() {
                options.folder = Some(PathBuf::from(arg));
            } else {
                options
                    .problems
                    .push(format!("only one folder can be opened; ignoring {arg:?}"));
            }
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::Options;
    use crate::prose::typography::ParagraphStyle;
    use crate::theme::ThemeName;

    fn parse(args: &[&str]) -> Options {
        Options::parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn no_arguments_mean_slate_dark_and_the_sample() {
        let options = parse(&[]);
        assert_eq!(options.theme, ThemeName::SlateDark);
        assert_eq!(options.folder, None);
        assert!(options.problems.is_empty());
    }

    #[test]
    fn a_theme_is_named_with_a_space_or_an_equals_sign() {
        assert_eq!(
            parse(&["--theme", "warm-light"]).theme,
            ThemeName::WarmLight
        );
        assert_eq!(parse(&["--theme=sepia-dark"]).theme, ThemeName::SepiaDark);
        assert_eq!(parse(&["--theme=slate-dark"]).theme, ThemeName::SlateDark);
    }

    #[test]
    fn the_last_theme_counts() {
        let options = parse(&["--theme=warm-light", "--theme", "sepia-dark"]);
        assert_eq!(options.theme, ThemeName::SepiaDark);
        assert!(options.problems.is_empty());
    }

    #[test]
    fn an_unknown_or_missing_theme_means_slate_dark_and_is_reported() {
        let unknown = parse(&["--theme", "neon"]);
        assert_eq!(unknown.theme, ThemeName::SlateDark);
        assert_eq!(unknown.problems.len(), 1);
        assert!(unknown.problems[0].contains("neon"));
        let missing = parse(&["--theme"]);
        assert_eq!(missing.theme, ThemeName::SlateDark);
        assert_eq!(missing.problems.len(), 1);
        let after_good = parse(&["--theme=warm-light", "--theme=neon"]);
        assert_eq!(after_good.theme, ThemeName::SlateDark);
    }

    #[test]
    fn the_first_other_argument_is_the_folder() {
        let options = parse(&["--theme=warm-light", "stories/one", "stories/two", "--odd"]);
        assert_eq!(options.folder, Some(PathBuf::from("stories/one")));
        assert_eq!(options.problems.len(), 2);
    }

    #[test]
    fn no_arguments_mean_the_web_serial_block_style() {
        assert_eq!(parse(&[]).paragraph_style, ParagraphStyle::WebSerialBlock);
    }

    #[test]
    fn a_paragraph_style_is_named_with_a_space_or_an_equals_sign() {
        assert_eq!(
            parse(&["--paragraph-style", "book-indent"]).paragraph_style,
            ParagraphStyle::BookIndent
        );
        assert_eq!(
            parse(&["--paragraph-style=web-serial"]).paragraph_style,
            ParagraphStyle::WebSerialBlock
        );
        let both = parse(&["--theme=warm-light", "--paragraph-style=book-indent"]);
        assert_eq!(both.theme, ThemeName::WarmLight);
        assert_eq!(both.paragraph_style, ParagraphStyle::BookIndent);
        assert!(both.problems.is_empty());
    }

    #[test]
    fn the_last_paragraph_style_counts() {
        let options = parse(&[
            "--paragraph-style=book-indent",
            "--paragraph-style",
            "web-serial",
        ]);
        assert_eq!(options.paragraph_style, ParagraphStyle::WebSerialBlock);
    }

    #[test]
    fn an_unknown_or_missing_paragraph_style_means_web_serial_and_is_reported() {
        let unknown = parse(&["--paragraph-style", "justified"]);
        assert_eq!(unknown.paragraph_style, ParagraphStyle::WebSerialBlock);
        assert_eq!(unknown.problems.len(), 1);
        assert!(unknown.problems[0].contains("justified"));
        let missing = parse(&["--paragraph-style"]);
        assert_eq!(missing.paragraph_style, ParagraphStyle::WebSerialBlock);
        assert_eq!(missing.problems.len(), 1);
    }

    #[test]
    fn an_option_that_only_starts_with_a_known_name_is_not_that_option() {
        let options = parse(&["--themed=x", "--paragraph-styles"]);
        assert_eq!(options.problems.len(), 2);
        assert_eq!(options.theme, ThemeName::SlateDark);
    }
}
