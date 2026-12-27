#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(any(test, windows))]
mod model;
#[cfg(windows)]
mod win;
#[cfg(windows)]
fn main() {
    unsafe { win::run() }
}
#[cfg(not(windows))]
fn main() {
    eprintln!("nextshot requires Windows 10 or 11")
}
