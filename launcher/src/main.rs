// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(e) = csr::ui::run() {
        csr::ui::fatal(&e.to_string());
    }
}
