#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod auth;
#[cfg(windows)]
mod filesystem;
#[cfg(windows)]
mod server;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    if let Err(err) = ui::run() {
        native_windows_gui::error_message("SSH Switch", &err.to_string());
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("SSH Switch runs on Windows only.");
}
