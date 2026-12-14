pub const ACTION_REQUIRED_PREVIEW_PREFIX: &str = "[ ! ] Action Required";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionRequiredTitleItem {
    Spinner,
    Approval,
    UserInput,
    Thread,
}

pub fn build_action_required_title_text<I, F>(
    prefix: &str,
    items: I,
    excluded_items: &[ActionRequiredTitleItem],
    mut value_for: F,
) -> String
where
    I: IntoIterator<Item = ActionRequiredTitleItem>,
    F: FnMut(ActionRequiredTitleItem) -> Option<String>,
{
    let mut parts = vec![prefix.to_string()];
    for item in items {
        if item == ActionRequiredTitleItem::Spinner || excluded_items.contains(&item) {
            continue;
        }
        if let Some(value) = value_for(item) {
            parts.push(value);
        }
    }
    parts.join(" | ")
}

#[cfg(test)]
#[path = "action_required_title_tests.rs"]
mod tests;
