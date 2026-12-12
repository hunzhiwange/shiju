use super::allowlist::CommandAllowlistEntry;

pub fn is_safe_flag(arg: &str, entry: &CommandAllowlistEntry) -> bool {
    entry.safe_flags.iter().any(|flag| matches_flag(arg, flag))
}

pub fn is_unsafe_flag(arg: &str, entry: &CommandAllowlistEntry) -> bool {
    entry.unsafe_flags.iter().any(|flag| matches_flag(arg, flag))
}

fn matches_flag(arg: &str, flag: &str) -> bool {
    arg == flag
        || arg.strip_prefix(flag).is_some_and(|suffix| {
            suffix.starts_with('=') || (!flag.starts_with("--") && !suffix.is_empty())
        })
}
#[cfg(test)]
#[path = "flag_validator_tests.rs"]
mod flag_validator_tests;
