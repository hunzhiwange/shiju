use super::path_utils::{expand_user_path, looks_like_path};
use super::shell_lexer::{skip_env_assignments, split_unquoted_segments, strip_wrapping_quotes};
use super::shell_redirect::{attached_short_option_value, redirection_target};

enum RedirectionPathCheck {
    NotRedirection,
    Allowed,
    Blocked(String),
}

enum TokenPathCheck {
    Ignored,
    Blocked(String),
}

pub fn is_allowlist_entry_match(allowed: &str, executable: &str, executable_base: &str) -> bool {
    let allowed = strip_wrapping_quotes(allowed.trim()).trim();
    if allowed.is_empty() {
        return false;
    }

    if allowed == "*" {
        return true;
    }

    if looks_like_path(allowed) {
        let allowed_path = expand_user_path(allowed);
        let executable_path = expand_user_path(executable);
        return executable_path == allowed_path;
    }

    allowed == executable_base
}

pub fn find_forbidden_path_argument<F>(command: &str, is_path_allowed: F) -> Option<String>
where
    F: Fn(&str) -> bool,
{
    let segments = split_unquoted_segments(command);
    for segment in segments {
        let cmd_part = skip_env_assignments(&segment);
        let mut words = cmd_part.split_whitespace();
        let executable_word = words.next();
        if executable_word.is_none() {
            continue;
        }
        let executable = executable_word.expect("executable word was checked");

        if let RedirectionPathCheck::Blocked(blocked) =
            check_redirection_path(executable, &is_path_allowed)
        {
            return Some(blocked);
        }

        for token in words {
            match check_argument_token(token, &is_path_allowed) {
                TokenPathCheck::Blocked(blocked) => return Some(blocked),
                TokenPathCheck::Ignored => {}
            }
        }
    }

    None
}

fn check_argument_token<F>(token: &str, is_path_allowed: &F) -> TokenPathCheck
where
    F: Fn(&str) -> bool,
{
    let candidate = strip_wrapping_quotes(token).trim();
    if candidate.is_empty() {
        return TokenPathCheck::Ignored;
    }
    if candidate.contains("://") {
        return TokenPathCheck::Ignored;
    }

    match check_redirection_path(candidate, is_path_allowed) {
        RedirectionPathCheck::Blocked(blocked) => return TokenPathCheck::Blocked(blocked),
        RedirectionPathCheck::Allowed => return TokenPathCheck::Ignored,
        RedirectionPathCheck::NotRedirection => {}
    }

    if candidate.starts_with('-') {
        return check_option_token(candidate, is_path_allowed);
    }

    check_plain_token(candidate, is_path_allowed)
}

fn check_option_token<F>(candidate: &str, is_path_allowed: &F) -> TokenPathCheck
where
    F: Fn(&str) -> bool,
{
    let blocked = forbidden_option_value(candidate, is_path_allowed);
    if blocked.is_none() {
        return TokenPathCheck::Ignored;
    }
    TokenPathCheck::Blocked(blocked.expect("blocked option path was checked"))
}

fn check_plain_token<F>(candidate: &str, is_path_allowed: &F) -> TokenPathCheck
where
    F: Fn(&str) -> bool,
{
    let blocked = forbidden_path_candidate(candidate, is_path_allowed);
    if blocked.is_none() {
        return TokenPathCheck::Ignored;
    }
    TokenPathCheck::Blocked(blocked.expect("blocked plain path was checked"))
}

fn check_redirection_path<F>(token: &str, is_path_allowed: &F) -> RedirectionPathCheck
where
    F: Fn(&str) -> bool,
{
    let target = redirection_target(strip_wrapping_quotes(token));
    if target.is_none() {
        return RedirectionPathCheck::NotRedirection;
    }
    let target = target.expect("redirection target was checked");
    match forbidden_path_candidate(target, is_path_allowed) {
        Some(blocked) => RedirectionPathCheck::Blocked(blocked),
        None => RedirectionPathCheck::Allowed,
    }
}

fn forbidden_option_value<F>(candidate: &str, is_path_allowed: &F) -> Option<String>
where
    F: Fn(&str) -> bool,
{
    let value = match candidate.split_once('=') {
        Some((_, value)) => value,
        None => attached_short_option_value(candidate)?,
    };
    forbidden_path_candidate(value, is_path_allowed)
}

fn forbidden_path_candidate<F>(raw: &str, is_path_allowed: &F) -> Option<String>
where
    F: Fn(&str) -> bool,
{
    let candidate = strip_wrapping_quotes(raw.trim()).trim();
    if candidate.is_empty() {
        return None;
    }
    if candidate.contains("://") {
        return None;
    }
    if !looks_like_path(candidate) {
        return None;
    }
    if is_path_allowed(candidate) {
        return None;
    }
    Some(candidate.to_string())
}

#[cfg(test)]
#[path = "allowlist_tests.rs"]
mod allowlist_tests;
