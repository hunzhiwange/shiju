fn wildcard_match_exact(input: &str, pattern: &str) -> bool {
    let mut inp = input;
    let mut pat = pattern;
    let mut star_pat: Option<&str> = None;
    let mut star_inp = "";

    while let Some(inp_ch) = inp.chars().next() {
        match pat.chars().next() {
            Some('*') => {
                while let Some(rest) = pat.strip_prefix('*') {
                    pat = rest;
                }
                if pat.is_empty() {
                    return true;
                }
                star_pat = Some(pat);
                star_inp = inp;
            }
            Some('?') => {
                inp = &inp[inp_ch.len_utf8()..];
                pat = &pat[1..];
            }
            Some(pat_ch) if pat_ch == inp_ch => {
                let len = inp_ch.len_utf8();
                inp = &inp[len..];
                pat = &pat[len..];
            }
            _ => {
                if let Some(saved_pat) = star_pat
                    && let Some(next_ch) = star_inp.chars().next()
                {
                    star_inp = &star_inp[next_ch.len_utf8()..];
                    inp = star_inp;
                    pat = saved_pat;
                } else {
                    return false;
                }
            }
        }
    }

    pat.bytes().all(|byte| byte == b'*')
}

pub fn matches(input: &str, pattern: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix(" *")
        && wildcard_match_exact(input, prefix)
    {
        return true;
    }
    wildcard_match_exact(input, pattern)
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
