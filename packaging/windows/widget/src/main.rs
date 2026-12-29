//! Preview of Spotifast's Windows widget, run by the Widgets Board.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
#[allow(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    dead_code,
    clippy::all
)]
mod bindings;
mod card;
mod channel;
#[cfg(windows)]
mod provider;
#[cfg(mac_link)]
mod start;

fn main() {
    #[cfg(windows)]
    provider::run();
}
