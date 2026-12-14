use crate::shell::ast::{ParsedCommand, strip_wrappers};
use crate::shell::sed::validate_sed_command;

mod allowlist;
mod flag_validator;

pub use allowlist::{COMMAND_ALLOWLIST, CommandAllowlistEntry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadonlyCheckResult {
    Readonly,
    NotReadonly { reason: String },
    UnknownFlag { flag: String },
}

impl ReadonlyCheckResult {
    pub fn is_readonly(&self) -> bool {
        matches!(self, Self::Readonly)
    }
}

pub fn check_readonly_constraints(cmd: &ParsedCommand) -> ReadonlyCheckResult {
    let (name, args, has_glob, has_variable_expansion) = match cmd {
        ParsedCommand::Ast(_, info) => {
            let info = strip_wrappers(info);
            (
                base_command_name(&info.name).to_string(),
                info.args,
                info.has_glob,
                info.has_variable_expansion,
            )
        }
        ParsedCommand::Fallback { tokens, .. } => {
            let Some((name, args)) = tokens.split_first() else {
                return ReadonlyCheckResult::NotReadonly { reason: "empty command".into() };
            };
            (base_command_name(name).to_string(), args.to_vec(), false, false)
        }
    };

    if name == "sed" {
        return match validate_sed_command(cmd) {
            crate::shell::sed::SedValidationResult::Allowed { in_place, .. }
                if !in_place =>
            {
                ReadonlyCheckResult::Readonly
            }
            crate::shell::sed::SedValidationResult::Allowed { .. } => {
                ReadonlyCheckResult::NotReadonly {
                    reason: "sed in-place edit is not read-only".into(),
                }
            }
            crate::shell::sed::SedValidationResult::Blocked { reason } => {
                ReadonlyCheckResult::NotReadonly { reason }
            }
        };
    }

    let Some(entry) = allowlist::find_allowlist_entry(&name) else {
        return ReadonlyCheckResult::NotReadonly {
            reason: format!("command `{name}` is not in readonly allowlist"),
        };
    };

    let consumed = match allowlist::matched_subcommand_len(entry, &args) {
        Some(consumed) => consumed,
        None if entry.subcommands.is_some() => {
            return ReadonlyCheckResult::NotReadonly {
                reason: "subcommand is not marked read-only".into(),
            };
        }
        None => 0,
    };

    let mut after_double_dash = false;
    for arg in &args[consumed..] {
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }
        if after_double_dash || arg == "-" {
            continue;
        }
        if !arg.starts_with('-') && !arg.starts_with("+%") {
            continue;
        }

        if flag_validator::is_unsafe_flag(arg, entry) {
            return ReadonlyCheckResult::NotReadonly { reason: format!("unsafe flag: {arg}") };
        }

        if !entry.allow_any_flag && !flag_validator::is_safe_flag(arg, entry) {
            return ReadonlyCheckResult::UnknownFlag { flag: arg.clone() };
        }
    }

    if name == "find" && has_glob && !has_variable_expansion {
        return ReadonlyCheckResult::Readonly;
    }

    if has_glob || has_variable_expansion {
        return ReadonlyCheckResult::NotReadonly {
            reason: "unquoted glob or variable expansion".into(),
        };
    }

    ReadonlyCheckResult::Readonly
}

fn base_command_name(command: &str) -> &str {
    command.rsplit('/').next().unwrap_or(command)
}

#[cfg(test)]
#[path = "allowlist_tests.rs"]
mod allowlist_tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
