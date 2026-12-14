use std::path::PathBuf;

use regex::Regex;
use thiserror::Error;

use crate::shell::ast::ParsedCommand;

use super::validation::{
    SedCommandKind, SedInvocation, SedValidationResult, parse_substitute_parts,
    validate_sed_command,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SedEdit {
    pub file: PathBuf,
    pub pattern: String,
    pub replacement: String,
    pub flags: String,
    pub extended_regex: bool,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SedParseError {
    #[error("sed command is not an in-place substitute edit")]
    NotInPlaceSubstitute,
    #[error("sed validation failed: {0}")]
    Validation(String),
    #[error("sed edit must target exactly one file")]
    InvalidTargetCount,
    #[error("sed substitute expression is malformed")]
    MalformedSubstitute,
    #[error("failed to compile regex: {0}")]
    InvalidRegex(String),
}

impl SedEdit {
    pub fn parse(cmd: &ParsedCommand) -> Result<Self, SedParseError> {
        let validation = validate_sed_command(cmd);
        let SedValidationResult::Allowed { kind, in_place, files, extended_regex } = validation
        else {
            let SedValidationResult::Blocked { reason } = validation else { unreachable!() };
            if parse_invocation(cmd)
                .is_some_and(|invocation| invocation.in_place && invocation.script.starts_with('s'))
            {
                return Err(SedParseError::MalformedSubstitute);
            }
            return Err(SedParseError::Validation(reason));
        };

        if !in_place {
            return Err(SedParseError::NotInPlaceSubstitute);
        }
        let SedCommandKind::Substitute { script } = kind else {
            return Err(SedParseError::NotInPlaceSubstitute);
        };
        if files.len() != 1 {
            return Err(SedParseError::InvalidTargetCount);
        }

        let (pattern, replacement, flags) =
            parse_substitute_parts(&script).ok_or(SedParseError::MalformedSubstitute)?;

        Ok(Self { file: PathBuf::from(&files[0]), pattern, replacement, flags, extended_regex })
    }

    pub fn apply_to_content(&self, content: &str) -> Result<String, SedParseError> {
        let regex = Regex::new(&self.pattern)
            .map_err(|error| SedParseError::InvalidRegex(error.to_string()))?;
        let replace_all = self.flags.contains('g');

        let mut output = String::new();
        for chunk in content.split_inclusive('\n') {
            let replaced = if replace_all {
                regex.replace_all(chunk, self.replacement.as_str()).to_string()
            } else {
                regex.replace(chunk, self.replacement.as_str()).to_string()
            };
            output.push_str(&replaced);
        }

        if !content.ends_with('\n') && output.ends_with('\n') && !replace_all {
            output.pop();
        }

        Ok(output)
    }
}

pub(crate) fn parse_invocation(cmd: &ParsedCommand) -> Option<SedInvocation> {
    SedInvocation::from_command(cmd)
}
