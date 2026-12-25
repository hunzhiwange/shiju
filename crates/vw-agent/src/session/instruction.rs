#[cfg(test)]
use crate::config;
pub use session_engine::instruction::*;
#[cfg(test)]
use session_instructions::fetch_url;
#[cfg(test)]
#[path = "instruction_rules.rs"]
mod instruction_rules;
#[cfg(test)]
#[path = "../../../libs/session-engine/tests/host_suites/instruction_tests.rs"]
mod instruction_tests;
