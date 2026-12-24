//! What the program is told on the command line.

use std::path::PathBuf;

use crate::theme::ThemeName;

/// The theme to start in and the folder to open.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Slate Dark unless `--theme` names another.
    pub theme: ThemeName,
    /// A folder whose `.md` files are opened. Without one a sample is used.
    pub folder: Option<PathBuf>,
    /// Things about the arguments that were not understood, one line each.
    pub problems: Vec<String>,
}

impl Options {
    /// Reads the arguments after the program's name: `--theme <name>` or
    /// `--theme=<name>` (the last one counts), and at most one folder. A theme
    /// that is missing or unknown means Slate Dark.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let value = if arg == "--theme" {
                match args.next() {
                    Some(value) => Some(value),
                    None => {
                        options.theme = ThemeName::default();
                        options
                            .problems
                            .push("--theme needs a name; using slate-dark".into());
                        continue;
                    }
                }
            } else {
                arg.strip_prefix("--theme=").map(str::to_owned)
            };
            if let Some(value) = value {
                options.theme = ThemeName::from_slug(&value).unwrap_or_else(|| {
                    options
                        .problems
                        .push(format!("unknown theme {value:?}; using slate-dark"));
                    ThemeName::default()
                });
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
}
