#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod locale;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod screens;
#[cfg(windows)]
mod shell;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    native::run().into()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Quiet Shelf requires a Windows 11 desktop.");
}
