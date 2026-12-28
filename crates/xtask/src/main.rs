//! Developer tasks, run with `cargo xtask <task>`. Never part of the program.

mod fixture;
mod prose;
mod rng;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask build-500k-fixture";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["build-500k-fixture"] => build_fixture(&default_fixture_folder()),
        // A hidden option for writing elsewhere, such as a temporary folder.
        ["build-500k-fixture", "--out", out] => build_fixture(Path::new(out)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// `target/fixtures/500k/` in the workspace, whatever build folder Cargo is
/// told to use.
fn default_fixture_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask lives two folders below the workspace")
        .join("target")
        .join("fixtures")
        .join("500k")
}

fn build_fixture(out: &Path) -> ExitCode {
    match fixture::build(out, &fixture::FULL) {
        Ok(stats) => {
            println!(
                "wrote {} arcs, {} chapters, {} scenes ({} files, {} bytes) to {}",
                stats.arcs,
                stats.chapters,
                stats.scenes,
                stats.files,
                stats.bytes,
                out.display()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}
