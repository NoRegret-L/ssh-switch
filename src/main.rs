#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod state;

#[cfg(windows)]
mod service;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    use std::process::ExitCode;
    let mut args = std::env::args_os().skip(1);
    let code = match args.next() {
        None => match ui::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                native_windows_gui::error_message("SSH Switch", &err.to_string());
                ExitCode::FAILURE
            }
        },
        Some(arg) => {
            let action = arg.to_str().and_then(state::Action::parse);
            if let (Some(action), None) = (action, args.next()) {
                match service::perform(action) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(err) => {
                        native_windows_gui::error_message("SSH Switch", &err.to_string());
                        ExitCode::FAILURE
                    }
                }
            } else {
                ExitCode::FAILURE
            }
        }
    };
    std::process::exit(if code == ExitCode::SUCCESS { 0 } else { 1 });
}

#[cfg(not(windows))]
fn main() {
    eprintln!("SSH Switch runs on Windows only.");
}
