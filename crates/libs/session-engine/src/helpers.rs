use serde_json::Value;
use std::collections::HashSet;
use tool_assembly::tool_search::TOOL_SEARCH_ID;
use tool_types as tools;
use vw_api_chat::INHERIT_MCP_TOOLS;
use vw_api_tools::ToolSource;

pub trait HelperHost {
    fn specs(model: Option<&str>) -> Vec<tools::ToolSpec>;
    fn sanitize_tool_input(name: &str, arguments: &str) -> String;
}

pub fn allowed_tool_ids<H: HelperHost>(model: Option<&str>) -> HashSet<String> {
    allowed_tool_ids_from_specs(&H::specs(model))
}

pub fn allowed_tool_ids_from_specs(specs: &[tools::ToolSpec]) -> HashSet<String> {
    specs
        .iter()
        .flat_map(|spec| std::iter::once(spec.id.clone()).chain(spec.aliases.iter().cloned()))
        .collect()
}

pub fn allowed_tool_ids_for_request<H: HelperHost>(
    model: Option<&str>,
    options: &Value,
) -> HashSet<String> {
    let specs = H::specs(model);
    allowed_tool_ids_for_request_from_specs(&specs, options)
}

pub fn allowed_tool_ids_for_request_from_specs(
    specs: &[tools::ToolSpec],
    options: &Value,
) -> HashSet<String> {
    if options.get("disable_tools").and_then(Value::as_bool).unwrap_or(false) {
        return HashSet::new();
    }

    let base = allowed_tool_ids_from_specs(specs);
    let Some(raw_tools) = options.get("allowed_tools").and_then(Value::as_array) else {
        return base;
    };

    let requested = raw_tools
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|tool| !tool.is_empty())
        .map(ToOwned::to_owned)
        .collect::<HashSet<_>>();

    let mut allowed: HashSet<_> = base
        .into_iter()
        .filter(|tool| {
            requested.contains(tool) || config_tools::is_required_in_restricted_request(tool)
        })
        .collect();

    if requested.contains(INHERIT_MCP_TOOLS) && !is_acp_request(options) {
        for spec in specs.iter().filter(|spec| {
            spec.source == ToolSource::Mcp && (spec.exposure.is_direct() || spec.exposure.is_deferred())
        }) {
            allowed.insert(spec.id.clone());
        }
    }
    allowed
}

pub(crate) fn workflow_allowed_tool_ids(
    specs: &[tools::ToolSpec],
    options: &Value,
    handoff: &Value,
    permitted: impl Fn(&tools::ToolSpec) -> bool,
) -> Result<HashSet<String>, &'static str> {
    let mut allowed = allowed_tool_ids_for_request_from_specs(specs, options);
    let search_allowed = allowed.contains(TOOL_SEARCH_ID)
        && specs.iter().any(|spec| spec.id == TOOL_SEARCH_ID && spec.exposure.is_direct() && permitted(spec));
    for (key, source) in [("tool_ids", ToolSource::Builtin), ("mcp_tool_ids", ToolSource::Mcp)] {
        let Some(requested) = handoff.get(key).and_then(Value::as_array) else { continue };
        let mut selected = HashSet::new();
        for id in requested {
            let spec = specs.iter().find(|spec| {
                spec.source == source
                    && (spec.exposure.is_direct() || spec.exposure.is_deferred())
                    && id.as_str().is_some_and(|id| spec.id == id || spec.aliases.iter().any(|alias| alias == id))
                    && allowed.contains(&spec.id)
                    && permitted(spec)
            }).ok_or("workflow tool or MCP selection is unavailable in this scope")?;
            selected.insert(spec.id.clone());
            selected.extend(spec.aliases.iter().cloned());
        }
        for spec in specs.iter().filter(|spec| spec.source == source) {
            if spec.id == "move_workflow_step" || selected.contains(&spec.id) {
                continue;
            }
            allowed.remove(&spec.id);
            for alias in &spec.aliases {
                allowed.remove(alias);
            }
        }
    }
    if specs.iter().any(|spec| spec.id == "move_workflow_step" && !permitted(spec)) {
        allowed.remove("move_workflow_step");
    }
    if search_allowed && specs.iter().any(|spec| spec.exposure.is_deferred() && allowed.contains(&spec.id)) {
        allowed.insert(TOOL_SEARCH_ID.into());
    } else if !search_allowed {
        allowed.remove(TOOL_SEARCH_ID);
    }
    Ok(allowed)
}

pub fn response_preview(text: &str) -> String {
    agent_util::truncate_with_ellipsis(
        &agent_util::credentials::scrub_credentials(text.trim()),
        240,
    )
}

pub fn tool_call_preview<H: HelperHost>(tool_name: &str, arguments: &str) -> String {
    let sanitized = H::sanitize_tool_input(tool_name, arguments);
    format!("{}({})", tool_name, agent_util::truncate_with_ellipsis(&sanitized, 120))
}

pub fn is_acp_request(options: &Value) -> bool {
    options.get("acp_test").and_then(Value::as_bool).unwrap_or(false)
        || options
            .get("acp_agent")
            .and_then(Value::as_str)
            .is_some_and(|value| !value.trim().is_empty())
}

pub fn should_execute_structured_tool_calls_locally(options: &Value) -> bool {
    !is_acp_request(options)
}

#[cfg(test)]
#[path = "helpers_visibility_tests.rs"]
mod visibility_tests;

#[cfg(test)]
#[path = "helpers_preview_tests.rs"]
mod preview_tests;
