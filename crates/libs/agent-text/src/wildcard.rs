use regex::Regex;

fn escape_regex(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '.' | '+' | '^' | '$' | '{' | '}' | '(' | ')' | '|' | '[' | ']' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub fn matches(input: &str, pattern: &str) -> bool {
    let mut escaped = escape_regex(pattern).replace('*', ".*").replace('?', ".");

    if escaped.ends_with(" .*") {
        escaped.truncate(escaped.len().saturating_sub(3));
        escaped.push_str("( .*)?");
    }

    let re = Regex::new(&format!("(?s)^{}$", escaped)).ok();
    re.is_some_and(|re| re.is_match(input))
}

pub fn all<T: Clone>(input: &str, patterns: &[(String, T)]) -> Option<T> {
    let mut sorted: Vec<(&String, &T)> = patterns.iter().map(|(k, v)| (k, v)).collect();
    sorted.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));

    let mut result: Option<&T> = None;
    for (pattern, value) in sorted {
        if matches(input, pattern) {
            result = Some(value);
        }
    }
    result.cloned()
}

pub struct StructuredInput {
    pub head: String,
    pub tail: Vec<String>,
}

pub fn all_structured<T: Clone>(input: &StructuredInput, patterns: &[(String, T)]) -> Option<T> {
    let mut sorted: Vec<(&String, &T)> = patterns.iter().map(|(k, v)| (k, v)).collect();
    sorted.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));

    let mut result: Option<&T> = None;
    for (pattern, value) in sorted {
        let parts: Vec<&str> = pattern.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }

        if !matches(&input.head, parts[0]) {
            continue;
        }

        if parts.len() == 1 || match_sequence(&input.tail, &parts[1..]) {
            result = Some(value);
        }
    }
    result.cloned()
}

fn match_sequence(items: &[String], patterns: &[&str]) -> bool {
    if patterns.is_empty() {
        return true;
    }

    let (first, rest) = patterns.split_first().unwrap();

    if *first == "*" {
        return match_sequence(items, rest);
    }

    for (i, item) in items.iter().enumerate() {
        if matches(item, first) && match_sequence(&items[i + 1..], rest) {
            return true;
        }
    }
    false
}
