use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CommandInfo {
    pub name: String,
    pub args: Vec<String>,
    pub redirects: Vec<Redirect>,
    pub pipes: Vec<PipeSegment>,
    pub subcommands: Vec<CommandInfo>,
    pub has_command_substitution: bool,
    pub has_process_substitution: bool,
    pub has_glob: bool,
    pub has_variable_expansion: bool,
    pub compound_operator: Option<CompoundOp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redirect {
    pub kind: RedirectKind,
    pub target: String,
    pub is_fd_duplicate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipeSegment {
    pub info: CommandInfo,
    pub position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompoundOp {
    And,
    Or,
    Sequence,
    Pipe,
    Subshell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RedirectKind {
    Stdin,
    Stdout,
    Stderr,
    Append,
    StdoutAndStderr,
    StderrAppend,
    Heredoc,
}
