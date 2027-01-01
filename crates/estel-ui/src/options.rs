//! What the program is told on the command line.

use std::path::PathBuf;

use crate::prose::typography::ParagraphStyle;
use crate::theme::ThemeName;

/// The theme and paragraph style named for this run and the project to
/// open. A theme or style named here wins over the saved one for this run
/// and is never saved by itself.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Options {
    /// The theme `--theme` names, when it names a known one.
    pub theme: Option<ThemeName>,
    /// The style `--paragraph-style` names, when it names a known one.
    pub paragraph_style: Option<ParagraphStyle>,
    /// The project folder to open. Without one the launcher shows.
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
    /// one folder. A name that is missing or unknown names nothing and is
    /// reported.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if let Some(value) = value_of(&arg, "--theme", &mut args) {
                options.theme = match value {
                    None => {
                        options
                            .problems
                            .push("--theme needs a name; ignoring it".into());
                        None
                    }
                    Some(value) => {
                        let theme = ThemeName::from_slug(&value);
                        if theme.is_none() {
                            options
                                .problems
                                .push(format!("unknown theme {value:?}; ignoring it"));
                        }
                        theme
                    }
                };
            } else if let Some(value) = value_of(&arg, "--paragraph-style", &mut args) {
                options.paragraph_style = match value {
                    None => {
                        options
                            .problems
                            .push("--paragraph-style needs a name; ignoring it".into());
                        None
                    }
                    Some(value) => {
                        let style = ParagraphStyle::from_slug(&value);
                        if style.is_none() {
                            options
                                .problems
                                .push(format!("unknown paragraph style {value:?}; ignoring it"));
                        }
                        style
                    }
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

    /// What the command line names as the settings layer of this run.
    pub fn switches(&self) -> crate::settings_state::Switches {
        crate::settings_state::Switches {
            theme: self.theme,
            paragraph_style: self.paragraph_style,
        }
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
    fn no_arguments_name_no_theme_and_no_folder() {
        let options = parse(&[]);
        assert_eq!(options.theme, None);
        assert_eq!(options.folder, None);
        assert!(options.problems.is_empty());
    }

    #[test]
    fn a_theme_is_named_with_a_space_or_an_equals_sign() {
        assert_eq!(
            parse(&["--theme", "warm-light"]).theme,
            Some(ThemeName::WarmLight)
        );
        assert_eq!(
            parse(&["--theme=sepia-dark"]).theme,
            Some(ThemeName::SepiaDark)
        );
        assert_eq!(
            parse(&["--theme=slate-dark"]).theme,
            Some(ThemeName::SlateDark)
        );
    }

    #[test]
    fn the_last_theme_counts() {
        let options = parse(&["--theme=warm-light", "--theme", "sepia-dark"]);
        assert_eq!(options.theme, Some(ThemeName::SepiaDark));
        assert!(options.problems.is_empty());
    }

    #[test]
    fn an_unknown_or_missing_theme_names_none_and_is_reported() {
        let unknown = parse(&["--theme", "neon"]);
        assert_eq!(unknown.theme, None);
        assert_eq!(unknown.problems.len(), 1);
        assert!(unknown.problems[0].contains("neon"));
        let missing = parse(&["--theme"]);
        assert_eq!(missing.theme, None);
        assert_eq!(missing.problems.len(), 1);
        let after_good = parse(&["--theme=warm-light", "--theme=neon"]);
        assert_eq!(after_good.theme, None);
    }

    #[test]
    fn the_first_other_argument_is_the_folder() {
        let options = parse(&["--theme=warm-light", "stories/one", "stories/two", "--odd"]);
        assert_eq!(options.folder, Some(PathBuf::from("stories/one")));
        assert_eq!(options.problems.len(), 2);
    }

    #[test]
    fn no_arguments_name_no_paragraph_style() {
        assert_eq!(parse(&[]).paragraph_style, None);
    }

    #[test]
    fn a_paragraph_style_is_named_with_a_space_or_an_equals_sign() {
        assert_eq!(
            parse(&["--paragraph-style", "book-indent"]).paragraph_style,
            Some(ParagraphStyle::BookIndent)
        );
        assert_eq!(
            parse(&["--paragraph-style=web-serial"]).paragraph_style,
            Some(ParagraphStyle::WebSerialBlock)
        );
        let both = parse(&["--theme=warm-light", "--paragraph-style=book-indent"]);
        assert_eq!(both.theme, Some(ThemeName::WarmLight));
        assert_eq!(both.paragraph_style, Some(ParagraphStyle::BookIndent));
        assert!(both.problems.is_empty());
    }

    #[test]
    fn the_last_paragraph_style_counts() {
        let options = parse(&[
            "--paragraph-style=book-indent",
            "--paragraph-style",
            "web-serial",
        ]);
        assert_eq!(
            options.paragraph_style,
            Some(ParagraphStyle::WebSerialBlock)
        );
    }

    #[test]
    fn an_unknown_or_missing_paragraph_style_names_none_and_is_reported() {
        let unknown = parse(&["--paragraph-style", "justified"]);
        assert_eq!(unknown.paragraph_style, None);
        assert_eq!(unknown.problems.len(), 1);
        assert!(unknown.problems[0].contains("justified"));
        let missing = parse(&["--paragraph-style"]);
        assert_eq!(missing.paragraph_style, None);
        assert_eq!(missing.problems.len(), 1);
    }

    #[test]
    fn an_option_that_only_starts_with_a_known_name_is_not_that_option() {
        let options = parse(&["--themed=x", "--paragraph-styles"]);
        assert_eq!(options.problems.len(), 2);
        assert_eq!(options.theme, None);
    }
}
