//! Developer tasks, run with `cargo xtask <task>`. Never part of the program.

mod fixture;
mod icon;
mod prose;
mod rng;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask build-500k-fixture | build-icon";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["build-500k-fixture"] => build_fixture(&fixture_folder()),
        ["build-icon"] => build_icon(&icon_path()),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// The program's icon, kept in the repository beside the program's sources.
fn icon_path() -> PathBuf {
    workspace_root()
        .join("crates")
        .join("estel-ui")
        .join("resources")
        .join("estel.ico")
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("xtask lives two folders below the workspace")
        .to_path_buf()
}

fn build_icon(out: &Path) -> ExitCode {
    match icon::write(out) {
        Ok(bytes) => {
            println!("wrote {bytes} bytes to {}", out.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xtask: cannot write {}: {error}", out.display());
            ExitCode::FAILURE
        }
    }
}

/// `target/fixtures/500k/` in the workspace, whatever build folder Cargo is
/// told to use.
fn fixture_folder() -> PathBuf {
    workspace_root()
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
