pub(crate) use session_engine::tool_parsing::{
    is_valid_tool_name, parse_tool_at, query_has_any_tool_calls_with_allowed,
};
pub(crate) fn query_has_any_tool_calls(query: &str) -> bool {
    super::super::helpers::query_has_any_tool_calls(query)
}
