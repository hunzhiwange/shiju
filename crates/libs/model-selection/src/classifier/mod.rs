//! 按优先级匹配查询规则；关键词忽略大小写，模式按区分大小写的子串匹配。

use config_routing::QueryClassificationConfig;

/// 匹配规则的提示和优先级，供调用方记录分类决策。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassificationDecision {
    /// 分类提示字符串，用于标识消息所属的类别
    pub hint: String,
    /// 匹配规则的优先级值，数值越大表示优先级越高
    pub priority: i32,
}

/// 返回匹配规则的提示；需要优先级时使用 [`classify_with_decision`]。
pub fn classify(config: &QueryClassificationConfig, message: &str) -> Option<String> {
    classify_with_decision(config, message).map(|decision| decision.hint)
}

/// 按优先级从高到低返回首个匹配规则；禁用、无规则或无匹配时返回 `None`。
/// 长度约束使用字节数，关键词或模式任一命中即可。
pub fn classify_with_decision(
    config: &QueryClassificationConfig,
    message: &str,
) -> Option<ClassificationDecision> {
    if !config.enabled || config.rules.is_empty() {
        return None;
    }

    let lower = message.to_lowercase();
    let len = message.len();

    let mut rules: Vec<_> = config.rules.iter().collect();
    rules.sort_by_key(|a| std::cmp::Reverse(a.priority));

    for rule in rules {
        if let Some(min) = rule.min_length
            && len < min {
                continue;
            }
        if let Some(max) = rule.max_length
            && len > max {
                continue;
            }

        // 关键词匹配（不区分大小写）和模式匹配（区分大小写）
        // 任一条件满足即视为匹配成功
        let keyword_hit =
            rule.keywords.iter().any(|kw: &String| lower.contains(&kw.to_lowercase()));
        let pattern_hit = rule.patterns.iter().any(|pat: &String| message.contains(pat.as_str()));

        if keyword_hit || pattern_hit {
            return Some(ClassificationDecision {
                hint: rule.hint.clone(),
                priority: rule.priority,
            });
        }
    }

    None
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
