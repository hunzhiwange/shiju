use model_types as model_provider;
use serde_json::json;
use vw_api_tools::{ListToolSpecsResponse, ToolSpecDto};

pub fn should_enable_search(provider_id: &str, enable_exa: bool) -> bool {
    provider_id.starts_with("vibewindow") || enable_exa
}

pub fn should_use_apply_patch(_model_id: &str) -> bool {
    true
}

fn filtered_specs(
    available: Vec<crate::ToolSpec>,
    enable_search: bool,
    use_patch: bool,
    client: &str,
) -> Vec<crate::ToolSpec> {
    available
    .into_iter()
    .filter(|t| {
        if (t.id == "codesearch" || crate::is_web_search_tool_id(t.id.as_str()))
            && !enable_search
        {
            return false;
        }

        if t.id == "apply_patch" {
            return use_patch;
        }

        if crate::is_question_tool_id(t.id.as_str())
            && !should_enable_question_tool(client)
        {
            return false;
        }

        true
    })
    .collect()
}

pub fn should_enable_question_tool(client: &str) -> bool {
    matches!(client, "app" | "cli" | "desktop")
}

pub fn specs(available: Vec<crate::ToolSpec>, model: Option<&str>, client: &str, enable_exa: bool) -> Vec<crate::ToolSpec> {

    let Some(model) = model.filter(|s| !s.trim().is_empty()) else {
        return filtered_specs(available, true, true, client);
    };

    let model = model.trim();

    let (provider_id, model_id) = if model.contains('/') {
        let parsed = model_provider::parse_model(model);
        (parsed.provider_id, parsed.model_id)
    } else {
        (String::new(), model.to_string())
    };

    let enable_search = should_enable_search(&provider_id, enable_exa);
    let use_patch = should_use_apply_patch(&model_id);
    filtered_specs(available, enable_search, use_patch, client)
}

pub fn spec_dtos(available: Vec<crate::ToolSpec>, model: Option<&str>, client: &str, enable_exa: bool) -> Vec<ToolSpecDto> {
    specs(available, model, client, enable_exa).into_iter().map(|spec| spec.to_dto()).collect()
}

pub fn list_tool_specs_response(available: Vec<crate::ToolSpec>, model: Option<&str>, client: &str, enable_exa: bool) -> ListToolSpecsResponse {
    ListToolSpecsResponse { items: spec_dtos(available, model, client, enable_exa) }
}

pub fn specs_json(available: Vec<crate::ToolSpec>, model: Option<&str>, client: &str, enable_exa: bool) -> serde_json::Value {
    serde_json::Value::Array(
        specs(available, model, client, enable_exa)
            .into_iter()
            .map(|s| {
                json!({
                    "id": s.id,
                    "description": s.description,
                    "parameters": s.input_schema
                })
            })
            .collect(),
    )
}

pub fn openai_tools_json(available: Vec<crate::ToolSpec>, model: Option<&str>, client: &str, enable_exa: bool) -> serde_json::Value {
    let mut specs = specs(available, model, client, enable_exa);

    specs.sort_by(|a, b| a.id.cmp(&b.id));

    serde_json::Value::Array(
        specs
            .into_iter()
            .map(|s| {
                json!({
                    "type": "function",
                    "function": {
                        "name": s.id,
                        "description": s.description,
                        "parameters": s.input_schema
                    }
                })
            })
            .collect(),
    )
}
