pub use permission_types::{Action, Rule, Ruleset};

use glob::Pattern;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;

pub fn wildcard_match(text: &str, pat: &str) -> bool {
    Pattern::new(pat).map(|p| p.matches(text)).unwrap_or(false)
}

pub fn from_config(permission: &Value, expand: impl Fn(&str) -> String) -> Ruleset {
    let mut out = Vec::new();
    let Some(obj) = permission.as_object() else {
        return out;
    };

    for (key, value) in obj {
        match value {
            Value::String(s) => {
                let action = parse_action(s);
                out.push(Rule { permission: key.to_string(), action, pattern: "*".to_string() });
            }
            Value::Object(map) => {
                for (pattern, action) in map {
                    if let Some(action) = action.as_str().map(parse_action) {
                        out.push(Rule {
                            permission: key.to_string(),
                            pattern: expand(pattern),
                            action,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_action(s: &str) -> Action {
    match s.trim() {
        "allow" => Action::Allow,
        "deny" => Action::Deny,
        _ => Action::Ask,
    }
}

pub fn merge(rulesets: &[Ruleset]) -> Ruleset {
    rulesets.iter().flat_map(|r| r.iter().cloned()).collect()
}

pub fn evaluate(permission: &str, pattern: &str, rulesets: &[Ruleset]) -> Rule {
    let merged = merge(rulesets);

    if let Some(rule) = merged
        .iter()
        .rev()
        .find(|r| wildcard_match(permission, &r.permission) && wildcard_match(pattern, &r.pattern))
    {
        return rule.clone();
    }

    Rule { action: Action::Ask, permission: permission.to_string(), pattern: "*".to_string() }
}

static EDIT_TOOLS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| ["edit", "write", "patch"].into_iter().collect());

pub fn disabled(tools: &[String], ruleset: &Ruleset) -> HashSet<String> {
    let mut result = HashSet::new();

    for tool in tools {
        let permission = if EDIT_TOOLS.contains(tool.as_str()) { "edit" } else { tool.as_str() };

        let rule = ruleset.iter().rev().find(|r| wildcard_match(permission, &r.permission));

        if let Some(rule) = rule {
            if rule.pattern == "*" && rule.action == Action::Deny {
                result.insert(tool.clone());
            }
        }
    }
    result
}

#[cfg(test)]
mod tests;
