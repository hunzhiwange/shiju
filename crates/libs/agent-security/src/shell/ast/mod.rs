pub mod command_info;
pub mod nodes;
pub mod parser;

pub use command_info::{WRAPPER_COMMANDS, strip_wrappers};
pub use nodes::{CommandInfo, CompoundOp, PipeSegment, Redirect, RedirectKind};
pub use parser::{BashAst, BashNode, ParseQuality};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedCommand {
    Ast(BashAst, CommandInfo),
    Fallback { raw: String, tokens: Vec<String> },
}

pub fn parse_command(command: &str) -> ParsedCommand {
    let (ast, quality) = BashAst::parse(command);
    if quality == ParseQuality::Fallback {
        return fallback_command(command);
    }

    match CommandInfo::from_ast(&ast) {
        Some(info) => ParsedCommand::Ast(ast, info),
        None => fallback_command(command),
    }
}

impl ParsedCommand {
    pub fn raw(&self) -> &str {
        match self {
            Self::Ast(ast, _) => ast.source(),
            Self::Fallback { raw, .. } => raw,
        }
    }

    pub fn info(&self) -> Option<&CommandInfo> {
        match self {
            Self::Ast(_, info) => Some(info),
            Self::Fallback { .. } => None,
        }
    }

    pub fn command_name(&self) -> Option<&str> {
        match self {
            Self::Ast(_, info) => Some(info.name.as_str()),
            Self::Fallback { tokens, .. } => tokens.first().map(String::as_str),
        }
    }

    pub fn args(&self) -> &[String] {
        match self {
            Self::Ast(_, info) => info.args.as_slice(),
            Self::Fallback { tokens, .. } => tokens.get(1..).unwrap_or(&[]),
        }
    }
}

fn fallback_command(command: &str) -> ParsedCommand {
    let tokens = shell_words::split(command).unwrap_or_default();
    tracing::debug!(
        command = command,
        token_count = tokens.len(),
        "shell command parsing fell back"
    );
    ParsedCommand::Fallback { raw: command.to_string(), tokens }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

#[cfg(test)]
#[path = "nodes_tests.rs"]
mod nodes_tests;

#[cfg(test)]
#[path = "command_info_tests.rs"]
mod command_info_tests;
