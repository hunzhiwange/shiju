use tui_contracts::action::V3SelectionItem;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceTierCommand {
    pub id: String,
    pub name: String,
    pub description: String,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SlashCommandItem {
    Vibe(V3SelectionItem),
    ServiceTier(ServiceTierCommand),
}
impl SlashCommandItem {
    pub fn id(&self) -> &str {
        match self {
            Self::Vibe(item) => &item.id,
            Self::ServiceTier(item) => &item.id,
        }
    }
    pub fn command(&self) -> &str {
        match self {
            Self::Vibe(item) => &item.label,
            Self::ServiceTier(item) => &item.name,
        }
    }
    pub fn description(&self) -> &str {
        match self {
            Self::Vibe(item) => item.description.as_deref().unwrap_or(""),
            Self::ServiceTier(item) => &item.description,
        }
    }
    pub fn available_during_task(&self) -> bool {
        true
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct BuiltinCommandFlags;
pub fn filter_slash_commands(
    items: &[V3SelectionItem],
    query: &str,
) -> Vec<V3SelectionItem> {
    let query = query.trim().to_lowercase();
    items
        .iter()
        .filter(|item| {
            query.is_empty()
                || item.label.to_lowercase().contains(&query)
                || item.id.to_lowercase().contains(&query)
        })
        .cloned()
        .collect()
}
pub fn commands_from_vibe_data(items: Vec<V3SelectionItem>) -> Vec<SlashCommandItem> {
    items.into_iter().map(SlashCommandItem::Vibe).collect()
}
#[cfg(test)]
#[path = "slash_commands_tests.rs"]
mod tests;
