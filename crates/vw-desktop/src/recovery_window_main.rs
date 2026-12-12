#![allow(dead_code, unused_imports, clippy::all, clippy::pedantic)]

mod app;
mod apps;
mod fonts;
#[path = "app/recovery_window_tests.rs"]
mod recovery_window_tests;

fn main() {
    recovery_window_tests::run();
}
