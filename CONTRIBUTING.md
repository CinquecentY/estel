# Contributing to Estel

Thank you for your interest in contributing to Estel.

## Development Environment

- **Rust:** the stable toolchain pinned in `rust-toolchain.toml` (Edition 2024); `rustup` installs it with `rustfmt` and `clippy`.
- **Windows 11 (x64):** Visual Studio Build Tools with the C++ desktop workload (MSVC and Windows 11 SDK).
- **Linux:** development headers for Vulkan, Wayland, X11, XCB, XKB, Fontconfig, and FreeType.

## Local Checks

Before opening a pull request, run the full workspace check suite from the repository root:

```sh
cargo fmt --all -- --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p estel-ui --features driver
```

All checks must pass without warnings.

## Large Test Project

`cargo xtask build-500k-fixture` writes a generated story of about 500,000 words to `target/fixtures/`. Git ignores that folder. Use it to check speed and memory, and never commit it.

## Commits and Pull Requests

- Write short, clear commit messages following [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (e.g. `feat(core): add scene frontmatter parser`, `fix(ui): preserve scroll offset on resize`).
- Keep pull requests focused on a single coherent change and describe how it was verified.
- `Cargo.lock` is tracked in the repository. Do not update dependency versions unless the pull request specifically calls for it.

## Licensing

All contributions to Estel's own code are licensed under `GPL-3.0-or-later` (see `LICENSE`). Do not introduce any dependency whose licence is incompatible with GPL-3.0.
