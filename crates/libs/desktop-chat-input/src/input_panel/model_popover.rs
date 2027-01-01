use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use desktop_ui_controls::glass::ResolvedGlassTokens;
use iced::Theme;
use iced::widget::{button, container};

pub const MODEL_POPOVER_SCROLLBAR_WIDTH: f32 = 4.0;
pub const MODEL_POPOVER_GUTTER_PX: f32 = 7.0;

pub fn model_popover_style(theme: &Theme) -> container::Style {
    super::styles::popover_style(theme)
}

pub fn model_popover_glass_style(tokens: &ResolvedGlassTokens) -> container::Style {
    super::styles::popover_glass_style(tokens)
}

pub fn model_option_button_style(
    theme: &Theme,
    status: button::Status,
    selected: bool,
    enabled: bool,
) -> button::Style {
    let mut style = super::styles::selectable_list_button_style(theme, status, selected);
    if !enabled && !selected {
        style.text_color = theme.palette().text.scale_alpha(0.55);
    }
    style
}

pub(crate) fn model_matches_query(
    query: &str,
    provider_id: &str,
    provider_name: &str,
    model_id: &str,
    model_name: &str,
) -> bool {
    if query.is_empty() {
        return true;
    }
    provider_id.to_ascii_lowercase().contains(query)
        || provider_name.to_ascii_lowercase().contains(query)
        || model_id.to_ascii_lowercase().contains(query)
        || model_name.to_ascii_lowercase().contains(query)
}

pub(super) fn model_media_labels(model: &ModelSummary) -> impl Iterator<Item = &'static str> {
    let declared =
        |pointer| model.detail.pointer(pointer).and_then(serde_json::Value::as_bool) == Some(true);
    [
        ("图片输入", model.attachment || declared("/capabilities/input/image")),
        ("图片输出", declared("/capabilities/output/image")),
        ("视频输入", declared("/capabilities/input/video")),
        ("视频输出", declared("/capabilities/output/video")),
    ]
    .into_iter()
    .filter_map(|(label, supported)| supported.then_some(label))
}

pub(crate) fn model_is_selected(current: &str, provider_id: &str, model_id: &str) -> bool {
    if current.contains('/') {
        current == format!("{}/{}", provider_id, model_id)
    } else {
        current == model_id
    }
}

pub(crate) fn truncated_model_name(name: &str) -> String {
    let max_chars = 26usize;
    if name.chars().count() > max_chars {
        name.chars().take(max_chars.saturating_sub(1)).collect::<String>() + "…"
    } else {
        name.to_string()
    }
}

pub fn model_toggle_label(providers: &[ProviderModelsSummary], model: &str) -> String {
    let parsed = model.split_once('/');
    let display = match parsed {
        Some((provider_id, model_id)) => providers
            .iter()
            .find(|p| p.id.as_str() == provider_id)
            .and_then(|p| p.models.iter().find(|m| m.id.as_str() == model_id))
            .map(|m| m.name.clone()),
        None => providers
            .iter()
            .find_map(|p| p.models.iter().find(|m| m.id.as_str() == model).map(|m| m.name.clone())),
    };

    display.unwrap_or_else(|| match parsed {
        Some((_, model_id)) => model_id.to_string(),
        None => model.to_string(),
    })
}

pub(crate) fn model_provider_icon_id(providers: &[ProviderModelsSummary], model: &str) -> String {
    if model.contains('/') {
        model.split('/').next().unwrap_or("agent").to_string()
    } else {
        providers
            .iter()
            .find_map(|p| p.models.iter().any(|m| m.id.as_str() == model).then_some(p.id.clone()))
            .unwrap_or_else(|| "agent".to_string())
    }
}

#[cfg(test)]
#[path = "model_popover_tests.rs"]
mod tests;
