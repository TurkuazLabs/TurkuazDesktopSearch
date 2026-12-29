// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/main.rs
// Amac: Tek masaustu giris noktasini tanimlar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Presentation

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod appearance;
#[cfg(windows)]
mod cache_store;
#[cfg(windows)]
mod general;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod native_theme;
#[cfg(windows)]
mod source;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod text;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() {
    windows::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Turkuaz Desktop Search is a Windows application.");
    std::process::exit(1);
}
