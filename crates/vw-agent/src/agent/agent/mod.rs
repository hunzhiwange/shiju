//! Agent 构建、运行与宿主集成测试入口。

mod builder;
mod core;
mod run;

#[cfg(test)]
#[path = "core_tests.rs"]
mod core_tests;
#[cfg(test)]
#[path = "run_tests.rs"]
mod run_tests;
#[cfg(test)]
#[path = "turn_tests.rs"]
mod turn_tests;

pub use builder::AgentBuilder;
pub use core::Agent;
#[cfg(not(target_arch = "wasm32"))]
pub use run::run;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
