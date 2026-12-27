// The release program has no console window. A driver or debug run keeps its
// stdin and stdout.
#![cfg_attr(
    all(not(debug_assertions), not(feature = "driver")),
    windows_subsystem = "windows"
)]

fn main() {
    estel_ui::run();
}
