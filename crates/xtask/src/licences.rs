//! `cargo xtask build-licences`: one text file with the licence of Estel
//! and the full licence texts of everything built into it, written from
//! the lock file and the package sources Cargo has already fetched.
//!
//! The file is the same bytes on every system: the package set is taken
//! for both download targets, everything is sorted, and every text ends
//! its lines with LF.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// One package built into the program, as `cargo tree` names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub licence: String,
    pub repository: Option<String>,
}

/// The licence texts a package ships.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shipped {
    Files(Vec<String>),
    Nothing,
}

/// Everything the file is written from.
pub struct Inputs {
    pub estel: String,
    /// Each bundled font's name and its licence text.
    pub fonts: Vec<(String, String)>,
    pub phosphor: String,
    pub packages: Vec<(Package, Shipped)>,
    /// The standard texts by SPDX id, sorted by id.
    pub standard: Vec<(String, String)>,
}

const HEADER: &str = "Licences of Estel and of everything built into it";
pub const RULE: &str = "========================================================================";
pub const NO_FILE: &str = "No licence file is included in this package.";
pub const STANDARD_AT_END: &str =
    "The standard text of each licence named stands at the end of this file.";
pub const PHOSPHOR_ABOVE: &str = "The text of Phosphor Icons above applies.";
/// The package of the icons, which ships no licence file of its own.
pub const PHOSPHOR_PACKAGE: &str = "phosphor-svgs";

/// The two systems the program is downloaded for.
const TARGETS: [&str; 2] = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"];

/// The standard texts, by SPDX id, for packages that ship no licence file.
const STANDARD: [(&str, &str); 3] = [
    ("Apache-2.0", include_str!("../licences/Apache-2.0.txt")),
    ("BSL-1.0", include_str!("../licences/BSL-1.0.txt")),
    ("MIT", include_str!("../licences/MIT.txt")),
];

/// The licences, by SPDX id, that may be built into a program under
/// GPL-3.0-or-later.
const FITS_THE_GPL: [&str; 14] = [
    "0BSD",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "ISC",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "Unicode-3.0",
    "Unlicense",
    "Zlib",
];

/// Whether `expression` leaves at least one way to use the package under
/// GPL-3.0-or-later: by `OR` one fitting way is enough, by `AND` every
/// part must fit.
pub fn fits_the_gpl(expression: &str) -> Result<bool, String> {
    satisfied(expression, &|term| FITS_THE_GPL.contains(&term)).map(|ways| ways.is_some())
}

/// The registry packages in the output of `cargo tree --prefix none
/// --format "{p}|{l}|{r}"`, sorted, each once. The workspace's own crates
/// are left out: they are Estel.
pub fn packages(tree: &str) -> Result<Vec<Package>, String> {
    let mut found = BTreeSet::new();
    for line in tree.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.contains('\u{1b}') {
            return Err(format!("cannot read the line {line:?} of cargo tree"));
        }
        let mut parts = line.splitn(3, '|');
        let (Some(id), Some(licence), Some(repository)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("cannot read the line {line:?} of cargo tree"));
        };
        let id = id.strip_suffix(" (proc-macro)").unwrap_or(id);
        if id.contains(" (") {
            continue;
        }
        let Some((name, version)) = id.rsplit_once(" v") else {
            return Err(format!("cannot read the package {id:?} of cargo tree"));
        };
        if licence.trim().is_empty() {
            return Err(format!("{name} {version} states no licence"));
        }
        let repository = repository.trim_end_matches(" (*)").trim();
        found.insert(Package {
            name: name.into(),
            version: version.into(),
            licence: licence.trim().into(),
            repository: (!repository.is_empty()).then(|| repository.into()),
        });
    }
    Ok(found.into_iter().collect())
}

/// The SPDX ids of `expression` whose standard texts are written for a
/// package that ships no licence file: of alternatives (`OR`, `/`) those
/// `known`, at least one; of `AND` every one. A licence with an exception
/// (`WITH`) needs the package's own text.
pub fn needed(expression: &str, known: &dyn Fn(&str) -> bool) -> Result<Vec<String>, String> {
    satisfied(expression, known)?
        .ok_or_else(|| format!("no standard text for the licence {expression:?}"))
}

/// The terms of `expression` that satisfy it, those `known`, or `None`
/// when no way through it is known. A term with an exception is known as
/// a whole: `Apache-2.0 WITH LLVM-exception`.
fn satisfied(expression: &str, known: &dyn Fn(&str) -> bool) -> Result<Satisfied, String> {
    let spaced = expression
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " OR ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    let ids = alternatives(&tokens, &mut at, known)?;
    if at != tokens.len() {
        return Err(format!("cannot read the licence {expression:?}"));
    }
    Ok(ids)
}

type Satisfied = Option<Vec<String>>;

fn alternatives(
    tokens: &[&str],
    at: &mut usize,
    known: &dyn Fn(&str) -> bool,
) -> Result<Satisfied, String> {
    let mut ids: Satisfied = None;
    loop {
        if let Some(found) = all_of(tokens, at, known)? {
            let list = ids.get_or_insert_with(Vec::new);
            for id in found {
                if !list.contains(&id) {
                    list.push(id);
                }
            }
        }
        if tokens.get(*at) != Some(&"OR") {
            return Ok(ids);
        }
        *at += 1;
    }
}

fn all_of(
    tokens: &[&str],
    at: &mut usize,
    known: &dyn Fn(&str) -> bool,
) -> Result<Satisfied, String> {
    let mut ids = Some(Vec::new());
    loop {
        let one = single(tokens, at, known)?;
        ids = ids.zip(one).map(|(mut all, one)| {
            all.extend(one);
            all
        });
        if tokens.get(*at) != Some(&"AND") {
            return Ok(ids);
        }
        *at += 1;
    }
}

fn single(
    tokens: &[&str],
    at: &mut usize,
    known: &dyn Fn(&str) -> bool,
) -> Result<Satisfied, String> {
    let token = *tokens
        .get(*at)
        .ok_or("a licence expression ends too early")?;
    *at += 1;
    if token == "(" {
        let inner = alternatives(tokens, at, known)?;
        if tokens.get(*at) != Some(&")") {
            return Err("a licence expression has no closing bracket".into());
        }
        *at += 1;
        return Ok(inner);
    }
    if ["OR", "AND", "WITH", ")"].contains(&token) {
        return Err(format!("a licence expression has {token} out of place"));
    }
    if tokens.get(*at) == Some(&"WITH") {
        let exception = tokens
            .get(*at + 1)
            .ok_or("a licence expression ends after WITH")?;
        *at += 2;
        let term = format!("{token} WITH {exception}");
        return Ok(known(&term).then(|| vec![term]));
    }
    Ok(known(token).then(|| vec![token.to_owned()]))
}

/// A licence text as the file holds it: without a byte order mark, every
/// line ended by LF, blank lines and spaces at its end dropped, one final
/// LF.
pub fn normalise(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    format!("{}\n", text.trim_end())
}

fn entry(package: &Package) -> String {
    let mut lines = format!(
        "{} {}\n  Licence: {}\n",
        package.name, package.version, package.licence
    );
    if let Some(repository) = &package.repository {
        lines.push_str(&format!("  Repository: {repository}\n"));
    }
    lines
}

/// The whole file.
pub fn render(inputs: &Inputs) -> Result<String, String> {
    for (package, _) in &inputs.packages {
        let name = format!("{} {}", package.name, package.version);
        if !fits_the_gpl(&package.licence).map_err(|error| format!("{name}: {error}"))? {
            return Err(format!(
                "{name}: the licence {:?} cannot be built into a program under GPL-3.0-or-later",
                package.licence
            ));
        }
    }
    let mut out = format!("{HEADER}\n");
    let mut section = |head: &str, text: &str| {
        out.push_str(&format!("{RULE}\n{head}\n{text}"));
    };
    section("Estel\nLicence: GPL-3.0-or-later\n", &inputs.estel);
    for (name, text) in &inputs.fonts {
        section(&format!("{name}\nLicence: OFL-1.1\n"), text);
    }
    section("Phosphor Icons\nLicence: MIT\n", &inputs.phosphor);

    // One section per distinct text, in the order the packages first ship it.
    let mut texts: Vec<&String> = Vec::new();
    for (_, shipped) in &inputs.packages {
        if let Shipped::Files(files) = shipped {
            for text in files {
                if !texts.contains(&text) {
                    texts.push(text);
                }
            }
        }
    }
    for text in texts {
        let heads: String = inputs
            .packages
            .iter()
            .filter(|(_, shipped)| matches!(shipped, Shipped::Files(files) if files.contains(text)))
            .map(|(package, _)| entry(package))
            .collect();
        section(&heads, text);
    }

    let known = |id: &str| inputs.standard.iter().any(|(known, _)| known == id);
    let mut used = BTreeSet::new();
    for (package, shipped) in &inputs.packages {
        if *shipped != Shipped::Nothing {
            continue;
        }
        let points = if package.name == PHOSPHOR_PACKAGE {
            PHOSPHOR_ABOVE
        } else {
            let ids = needed(&package.licence, &known)
                .map_err(|error| format!("{} {}: {error}", package.name, package.version))?;
            used.extend(ids);
            STANDARD_AT_END
        };
        let note = format!(
            "{NO_FILE} Its manifest states: {}. {points}\n",
            package.licence
        );
        section(&entry(package), &note);
    }

    if !used.is_empty() {
        out.push_str(&format!("{RULE}\nStandard licence texts\n"));
        for (id, text) in inputs.standard.iter().filter(|(id, _)| used.contains(id)) {
            out.push_str(&format!("{RULE}\n{id}\n\n{text}"));
        }
    }
    Ok(out)
}

/// Where the committed file differs from a fresh one, line ends aside.
pub fn differs(committed: &str, fresh: &str) -> Option<String> {
    let committed = committed.replace("\r\n", "\n");
    if committed == fresh {
        return None;
    }
    let line = committed
        .lines()
        .zip(fresh.lines())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| committed.lines().count().min(fresh.lines().count()));
    Some(format!("they differ from line {}", line + 1))
}

/// The licence texts a package ships in its source folder under
/// `registry` (Cargo's `registry/src`): its files named `LICENSE…`,
/// `LICENCE…`, `COPYING…` or `NOTICE…`, by name.
pub fn shipped(registry: &Path, package: &Package) -> Result<Shipped, String> {
    let folder_name = format!("{}-{}", package.name, package.version);
    let mut indexes: Vec<PathBuf> = std::fs::read_dir(registry)
        .map_err(|error| format!("cannot read {}: {error}", registry.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    indexes.sort();
    let Some(folder) = indexes
        .into_iter()
        .map(|index| index.join(&folder_name))
        .find(|folder| folder.is_dir())
    else {
        return Err(format!(
            "the sources of {} {} are not fetched; run cargo fetch --locked",
            package.name, package.version
        ));
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_file() && is_licence(path))
        .collect();
    files.sort();
    if files.is_empty() {
        return Ok(Shipped::Nothing);
    }
    files
        .iter()
        .map(|file| {
            std::fs::read(file)
                .map(|bytes| normalise(&bytes))
                .map_err(|error| format!("cannot read {}: {error}", file.display()))
        })
        .collect::<Result<_, _>>()
        .map(Shipped::Files)
}

fn is_licence(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    ["licen", "copying", "notice"]
        .iter()
        .any(|start| name.starts_with(start))
}

/// Cargo's folder of fetched registry sources.
fn registry_sources() -> Result<PathBuf, String> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")))
        .ok_or("cannot find Cargo's home folder")?;
    Ok(home.join("registry").join("src"))
}

/// The packages of the program on both download targets, as `cargo tree`
/// lists them without the network.
fn program_packages(root: &Path) -> Result<Vec<Package>, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = std::process::Command::new(cargo);
    command
        .current_dir(root)
        .args(["tree", "-p", "estel-ui", "-e", "normal"]);
    for target in TARGETS {
        command.args(["--target", target]);
    }
    let output = command
        .args(["--prefix", "none", "--format", "{p}|{l}|{r}"])
        .args(["--locked", "--offline", "--color", "never"])
        .output()
        .map_err(|error| format!("cannot run cargo tree: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo tree failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    packages(&String::from_utf8_lossy(&output.stdout))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read(path)
        .map(|bytes| normalise(&bytes))
        .map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// The file built from the workspace at `root`.
fn build(root: &Path) -> Result<String, String> {
    let assets = root.join("crates").join("estel-assets");
    let fonts = [
        ("Inter", "OFL-Inter.txt"),
        ("Merriweather", "OFL-Merriweather.txt"),
        ("JetBrains Mono", "OFL-JetBrainsMono.txt"),
        ("Fraunces", "OFL-Fraunces.txt"),
    ]
    .into_iter()
    .map(|(name, file)| Ok((name.to_owned(), read(&assets.join("fonts").join(file))?)))
    .collect::<Result<_, String>>()?;
    let registry = registry_sources()?;
    let packages = program_packages(root)?
        .into_iter()
        .map(|package| {
            let found = shipped(&registry, &package)?;
            Ok((package, found))
        })
        .collect::<Result<_, String>>()?;
    render(&Inputs {
        estel: read(&root.join("LICENSE"))?,
        fonts,
        phosphor: read(&assets.join("icons").join("LICENSE-Phosphor.txt"))?,
        packages,
        standard: STANDARD
            .iter()
            .map(|(id, text)| (id.to_string(), normalise(text.as_bytes())))
            .collect(),
    })
}

/// Writes the file to `out`, or with `check` compares it with the file
/// there. Returns what to say.
pub fn run(root: &Path, out: &Path, check: bool) -> Result<String, String> {
    let fresh = build(root)?;
    if check {
        let committed = std::fs::read_to_string(out)
            .map_err(|error| format!("cannot read {}: {error}", out.display()))?;
        return match differs(&committed, &fresh) {
            None => Ok(format!("{} is up to date", out.display())),
            Some(place) => Err(format!(
                "{} is out of date ({place}); run cargo xtask build-licences",
                out.display()
            )),
        };
    }
    std::fs::write(out, &fresh)
        .map_err(|error| format!("cannot write {}: {error}", out.display()))?;
    Ok(format!("wrote {} bytes to {}", fresh.len(), out.display()))
}

#[cfg(test)]
mod tests;
