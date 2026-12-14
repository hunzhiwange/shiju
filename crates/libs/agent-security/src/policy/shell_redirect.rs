use super::types::QuoteState;

fn is_token_boundary_char(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, ';' | '\n' | '|' | '&' | ')' | '(')
}

fn starts_with_literal(chars: &[char], start: usize, literal: &str) -> bool {
    let literal_chars: Vec<char> = literal.chars().collect();
    chars.get(start..start + literal_chars.len()).is_some_and(|slice| slice == literal_chars)
}

fn consume_stream_merge_redirect(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;

    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }

    if i >= chars.len() || chars[i] != '>' {
        return None;
    }
    i += 1;

    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }

    if i >= chars.len() || chars[i] != '&' {
        return None;
    }
    i += 1;

    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }

    let fd_start = i;
    while i < chars.len() && chars[i].is_ascii_digit() {
        i += 1;
    }

    if i == fd_start {
        return None;
    }

    Some(i - start)
}

fn consume_dev_null_redirect(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;

    if chars[i] == '&' {
        i += 1;
        if i >= chars.len() || chars[i] != '>' {
            return None;
        }
        i += 1;
    } else {
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }

        if i >= chars.len() || !matches!(chars[i], '>' | '<') {
            return None;
        }
        let op = chars[i];
        i += 1;

        if op == '>' && i < chars.len() && chars[i] == '>' {
            i += 1;
        }

        if op == '>' && i < chars.len() && chars[i] == '&' {
            i += 1;
        }
    }

    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }

    if !starts_with_literal(chars, i, "/dev/null") {
        return None;
    }
    i += "/dev/null".chars().count();

    if i < chars.len() && !is_token_boundary_char(chars[i]) {
        return None;
    }

    Some(i - start)
}

pub fn strip_supported_redirects(command: &str) -> String {
    let chars: Vec<char> = command.chars().collect();
    let mut out = String::with_capacity(command.len());
    let mut quote = QuoteState::None;
    let mut escaped = false;
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        match quote {
            QuoteState::Single => {
                if ch == '\'' {
                    quote = QuoteState::None;
                }
                out.push(ch);
                i += 1;
            }
            QuoteState::Double => {
                if escaped {
                    escaped = false;
                    out.push(ch);
                    i += 1;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    out.push(ch);
                    i += 1;
                    continue;
                }
                if ch == '"' {
                    quote = QuoteState::None;
                }
                out.push(ch);
                i += 1;
            }
            QuoteState::None => {
                if escaped {
                    escaped = false;
                    out.push(ch);
                    i += 1;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    out.push(ch);
                    i += 1;
                    continue;
                }
                if ch == '\'' {
                    quote = QuoteState::Single;
                    out.push(ch);
                    i += 1;
                    continue;
                }
                if ch == '"' {
                    quote = QuoteState::Double;
                    out.push(ch);
                    i += 1;
                    continue;
                }

                if ch == '|' && chars.get(i + 1).is_some_and(|next| *next == '&') {
                    out.push('|');
                    i += 2;
                    continue;
                }

                if let Some(consumed) = consume_stream_merge_redirect(&chars, i)
                    .or_else(|| consume_dev_null_redirect(&chars, i))
                {
                    i += consumed;
                    continue;
                }

                out.push(ch);
                i += 1;
            }
        }
    }

    out.trim_end().to_string()
}

pub fn attached_short_option_value(token: &str) -> Option<&str> {
    let body = token.strip_prefix('-')?;

    if body.starts_with('-') || body.len() < 2 {
        return None;
    }

    let value = body[1..].trim_start_matches('=').trim();

    if value.is_empty() { None } else { Some(value) }
}

pub fn redirection_target(token: &str) -> Option<&str> {
    let marker_idx = token.find(['<', '>'])?;

    let mut rest = &token[marker_idx + 1..];

    rest = rest.trim_start_matches(['<', '>']);

    rest = rest.trim_start_matches('&');

    rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());

    let trimmed = rest.trim();

    if trimmed.is_empty() { None } else { Some(trimmed) }
}

#[cfg(test)]
#[path = "shell_redirect_tests.rs"]
mod shell_redirect_tests;
