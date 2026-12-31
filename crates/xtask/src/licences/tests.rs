use super::*;

fn package(name: &str, version: &str, licence: &str, repository: &str) -> Package {
    Package {
        name: name.into(),
        version: version.into(),
        licence: licence.into(),
        repository: (!repository.is_empty()).then(|| repository.into()),
    }
}

#[test]
fn the_package_list_drops_the_workspace_and_repeats_and_is_sorted() {
    let tree = "\
estel-ui v0.5.0 (C:\\repo\\crates\\estel-ui)|GPL-3.0-or-later|
zeta v1.2.0|MIT|https://example.org/zeta
alpha v0.10.0 (proc-macro)|MIT OR Apache-2.0|
estel-io v0.5.0 (/home/me/repo/crates/estel-io)|GPL-3.0-or-later|
alpha v0.9.1|Apache-2.0|https://example.org/alpha (*)
zeta v1.2.0|MIT|https://example.org/zeta (*)

";
    let expected = vec![
        package("alpha", "0.10.0", "MIT OR Apache-2.0", ""),
        package("alpha", "0.9.1", "Apache-2.0", "https://example.org/alpha"),
        package("zeta", "1.2.0", "MIT", "https://example.org/zeta"),
    ];
    assert_eq!(packages(tree).unwrap(), expected);
    // The order of the lines never changes the list.
    let reversed: String = tree.lines().rev().map(|line| format!("{line}\n")).collect();
    assert_eq!(packages(&reversed).unwrap(), expected);
}

#[test]
fn a_package_without_a_stated_licence_is_refused_by_name() {
    let error = packages("quiet v1.0.0||https://example.org\n").unwrap_err();
    assert!(error.contains("quiet 1.0.0"), "{error}");
    assert!(packages("odd line without bars\n").is_err());
}

#[test]
fn a_line_with_colour_codes_is_refused_and_never_listed() {
    let coloured = "zeta v1.2.0|MIT|https://example.org/zeta \u{1b}[2m(*)\u{1b}[0m\n";
    let error = packages(coloured).unwrap_err();
    assert!(error.contains("zeta"), "{error}");
}

#[test]
fn the_standard_texts_needed_follow_or_and_and_with() {
    let known = |id: &str| ["MIT", "Apache-2.0", "BSL-1.0"].contains(&id);
    let table: [(&str, Result<Vec<&str>, ()>); 12] = [
        ("MIT", Ok(vec!["MIT"])),
        ("MIT OR Apache-2.0", Ok(vec!["MIT", "Apache-2.0"])),
        ("MIT/Apache-2.0", Ok(vec!["MIT", "Apache-2.0"])),
        (
            "MIT OR Apache-2.0 OR LGPL-2.1-or-later",
            Ok(vec!["MIT", "Apache-2.0"]),
        ),
        ("Zlib OR Apache-2.0 OR MIT", Ok(vec!["Apache-2.0", "MIT"])),
        (
            "(MIT OR Apache-2.0) AND BSL-1.0",
            Ok(vec!["MIT", "Apache-2.0", "BSL-1.0"]),
        ),
        ("(MIT OR Apache-2.0) AND Unicode-3.0", Err(())),
        ("Zlib OR LGPL-2.1-or-later", Err(())),
        ("Apache-2.0 WITH LLVM-exception", Err(())),
        ("MIT OR", Err(())),
        ("(MIT", Err(())),
        ("", Err(())),
    ];
    for (expression, wanted) in table {
        let got = needed(expression, &known).map_err(|_| ());
        let wanted = wanted.map(|ids| ids.into_iter().map(String::from).collect::<Vec<_>>());
        assert_eq!(got, wanted, "{expression}");
    }
}

#[test]
fn texts_are_read_with_one_line_end_and_no_mark() {
    assert_eq!(normalise(b"\xEF\xBB\xBFA\r\nB\rC\n\n  \n"), "A\nB\nC\n");
    assert_eq!(normalise(b"one"), "one\n");
    assert_eq!(normalise(b"  kept  \nindent\n"), "  kept  \nindent\n");
}

fn inputs() -> Inputs {
    Inputs {
        estel: "GPL TEXT\n".into(),
        fonts: vec![("Inter".into(), "OFL INTER\n".into())],
        phosphor: "PHOSPHOR MIT\n".into(),
        packages: vec![
            (
                package("alpha", "1.0.0", "MIT", "https://a"),
                Shipped::Files(vec!["MIT A\n".into()]),
            ),
            (
                package("beta", "2.0.0", "MIT OR Apache-2.0", ""),
                Shipped::Files(vec!["APACHE\n".into(), "MIT A\n".into()]),
            ),
            (
                package("gamma", "0.1.0", "Apache-2.0", "https://g"),
                Shipped::Files(vec!["APACHE\n".into()]),
            ),
            (
                package("delta", "3.0.0", "MIT OR Apache-2.0", "https://d"),
                Shipped::Nothing,
            ),
            (
                package(PHOSPHOR_PACKAGE, "0.5.0", "MIT", "https://p"),
                Shipped::Nothing,
            ),
        ],
        standard: vec![
            ("Apache-2.0".into(), "STANDARD APACHE\n".into()),
            ("BSL-1.0".into(), "STANDARD BOOST\n".into()),
            ("MIT".into(), "STANDARD MIT\n".into()),
        ],
    }
}

#[test]
fn the_file_reads_estel_then_fonts_icons_packages_and_the_standard_texts_used() {
    let rule = RULE;
    let expected = format!(
        "\
Licences of Estel and of everything built into it
{rule}
Estel
Licence: GPL-3.0-or-later

GPL TEXT
{rule}
Inter
Licence: OFL-1.1

OFL INTER
{rule}
Phosphor Icons
Licence: MIT

PHOSPHOR MIT
{rule}
alpha 1.0.0
  Licence: MIT
  Repository: https://a
beta 2.0.0
  Licence: MIT OR Apache-2.0

MIT A
{rule}
beta 2.0.0
  Licence: MIT OR Apache-2.0
gamma 0.1.0
  Licence: Apache-2.0
  Repository: https://g

APACHE
{rule}
delta 3.0.0
  Licence: MIT OR Apache-2.0
  Repository: https://d

{NO_FILE} Its manifest states: MIT OR Apache-2.0. {STANDARD_AT_END}
{rule}
{PHOSPHOR_PACKAGE} 0.5.0
  Licence: MIT
  Repository: https://p

{NO_FILE} Its manifest states: MIT. {PHOSPHOR_ABOVE}
{rule}
Standard licence texts
{rule}
Apache-2.0

STANDARD APACHE
{rule}
MIT

STANDARD MIT
"
    );
    assert_eq!(render(&inputs()).unwrap(), expected);
}

#[test]
fn a_package_without_a_file_and_no_known_licence_is_refused_by_name() {
    let mut inputs = inputs();
    inputs
        .packages
        .push((package("omega", "1.0.0", "Zlib", ""), Shipped::Nothing));
    let error = render(&inputs).unwrap_err();
    assert!(error.contains("omega 1.0.0"), "{error}");
}

#[test]
fn the_check_finds_a_package_added_or_removed_and_ignores_line_ends() {
    let written = render(&inputs()).unwrap();
    assert!(differs(&written, &written).is_none());
    assert!(differs(&written.replace('\n', "\r\n"), &written).is_none());
    let mut fewer = inputs();
    fewer.packages.remove(2);
    let fewer = render(&fewer).unwrap();
    assert!(differs(&written, &fewer).is_some(), "a package removed");
    assert!(differs(&fewer, &written).is_some(), "a package added");
}

#[test]
fn a_missing_source_folder_is_refused_by_name() {
    let registry = tempfile::tempdir().unwrap();
    let index = registry.path().join("index.example");
    std::fs::create_dir_all(index.join("alpha-1.0.0")).unwrap();
    std::fs::write(index.join("alpha-1.0.0").join("LICENSE-MIT"), "MIT A\r\n").unwrap();
    std::fs::write(index.join("alpha-1.0.0").join("Cargo.toml"), "[package]\n").unwrap();
    std::fs::write(index.join("alpha-1.0.0").join("COPYING"), "\u{feff}SECOND").unwrap();
    let alpha = package("alpha", "1.0.0", "MIT", "");
    assert_eq!(
        shipped(registry.path(), &alpha).unwrap(),
        Shipped::Files(vec!["SECOND\n".into(), "MIT A\n".into()])
    );
    let empty = index.join("beta-2.0.0");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(
        shipped(registry.path(), &package("beta", "2.0.0", "MIT", "")).unwrap(),
        Shipped::Nothing
    );
    let error = shipped(registry.path(), &package("gone", "9.9.9", "MIT", "")).unwrap_err();
    assert!(error.contains("gone 9.9.9"), "{error}");
}

/// Every package's licence must leave a way to use it under GPL-3.0 or
/// later: by `OR` one fitting way is enough, by `AND` every part must fit.
/// A package that does not fit is refused by name, whether or not it
/// ships its own text.
#[test]
fn a_licence_that_does_not_fit_the_gpl_is_refused_by_name() {
    let cases = [
        ("MIT", true),
        ("Apache-2.0 OR GPL-2.0-only", true),
        ("(MIT OR Apache-2.0) AND Unicode-3.0", true),
        ("Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT", true),
        ("MPL-2.0", true),
        ("MIT/Apache-2.0", true),
        ("MIT AND GPL-2.0-only", false),
        ("GPL-2.0-only", false),
        ("SSPL-1.0", false),
        ("Made-Up-1.0 OR Also-Made-Up", false),
        ("GPL-2.0-only/Proprietary", false),
        ("BSD-4-Clause", false),
    ];
    let mut wrong = Vec::new();
    for (licence, fits) in cases {
        for shipped in [Shipped::Files(vec!["OWN TEXT\n".into()]), Shipped::Nothing] {
            let mut inputs = inputs();
            inputs
                .packages
                .push((package("omega", "1.0.0", licence, ""), shipped.clone()));
            inputs
                .standard
                .push(("MPL-2.0".into(), "STANDARD MPL\n".into()));
            inputs
                .standard
                .push(("Unicode-3.0".into(), "STANDARD UNICODE\n".into()));
            let named = match render(&inputs) {
                Ok(_) => None,
                Err(error) => Some(error.contains("omega 1.0.0")),
            };
            if fits && named.is_some() {
                wrong.push(format!("{licence} ({shipped:?}) was refused"));
            }
            if !fits && named != Some(true) {
                wrong.push(format!("{licence} ({shipped:?}) was not refused by name"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
