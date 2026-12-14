mod parser;
mod validation;

pub use parser::{SedEdit, SedParseError};
pub use validation::{SedCommandKind, SedValidationResult, validate_sed_command};

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;

#[cfg(test)]
#[path = "validation_tests.rs"]
mod validation_tests;
