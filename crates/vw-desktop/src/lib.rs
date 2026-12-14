#![cfg_attr(all(test, target_os = "macos"), allow(linker_messages, reason = "Apple ld compact unwind size note; rust-lang/rust#159105"))]

#![allow(
	clippy::all,
	clippy::pedantic,
	clippy::type_complexity,
	clippy::only_used_in_recursion,
	clippy::field_reassign_with_default,
	clippy::needless_range_loop,
	clippy::too_many_arguments,
	clippy::should_implement_trait,
	clippy::needless_update,
	clippy::module_inception,
	clippy::nonminimal_bool,
	clippy::if_same_then_else,
	clippy::doc_lazy_continuation,
	clippy::explicit_counter_loop,
	clippy::redundant_locals,
	clippy::ptr_arg,
	clippy::manual_range_contains
)]

pub mod app;
pub mod apps;
pub mod fonts;

#[cfg(not(target_arch = "wasm32"))]
pub mod desktop_update_helper;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
include!("legacy_task_board_switches_exact_tests.rs");

pub use desktop_i18n::__;
