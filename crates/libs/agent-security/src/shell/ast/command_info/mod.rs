#[cfg(feature = "shell-ast")]
mod ast_walk;
mod scan;
mod wrappers;

use super::nodes::CommandInfo;
use super::parser::BashAst;

const MAX_SUBCOMMAND_DEPTH: usize = 8;

pub use wrappers::{WRAPPER_COMMANDS, strip_wrappers};

impl CommandInfo {
    #[cfg(feature = "shell-ast")]
    pub fn from_ast(ast: &BashAst) -> Option<Self> {
        ast_walk::from_ast(ast).or_else(|| Self::from_command(ast.source()))
    }

    #[cfg(not(feature = "shell-ast"))]
    pub fn from_ast(ast: &BashAst) -> Option<Self> {
        Self::from_command(ast.source())
    }

    pub fn from_command(command: &str) -> Option<Self> {
        scan::parse_command_info(command.trim(), 0)
    }
}
#[cfg(test)]
mod tests;
