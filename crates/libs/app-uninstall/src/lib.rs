pub mod packages;
#[cfg(test)]
mod packages_tests;

pub mod native;
#[cfg(all(test, unix))]
mod native_tests;

pub mod execute;
#[cfg(all(test, unix))]
mod execute_tests;

#[cfg(unix)]
pub mod local;

#[cfg(windows)]
#[path = "native_cli_windows.rs"]
pub mod local;

#[cfg(test)]
mod native_cli_windows_tests;
