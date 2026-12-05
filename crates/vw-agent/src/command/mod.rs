//! 项目命令查询与执行事件的兼容入口。
pub mod command;
#[cfg(test)]
#[path = "command_tests.rs"]
mod command_tests;

pub use command::*;
