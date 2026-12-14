use super::*;

#[test]
fn build_tool_instructions_includes_all_tools() {
    use crate::app::agent::security::SecurityPolicy;

    let security = Arc::new(SecurityPolicy::from_config(
        &crate::app::agent::config::AutonomyConfig::default(),
        std::path::Path::new("/tmp"),
    ));

    let tools = crate::app::agent::tools::default_tools(security);

    let instructions = build_tool_instructions(&tools);

    assert!(instructions.contains("## Tool Use Protocol"));

    assert!(instructions.contains(" "));

    assert!(instructions.contains("bash"));
    assert!(instructions.contains("file_read"));
    assert!(instructions.contains("file_edit"));
    assert!(instructions.contains("file_write"));
}

#[test]
fn tools_to_openai_format_produces_valid_schema() {
    use crate::app::agent::security::SecurityPolicy;

    let security = Arc::new(SecurityPolicy::from_config(
        &crate::app::agent::config::AutonomyConfig::default(),
        std::path::Path::new("/tmp"),
    ));

    let tools = crate::app::agent::tools::default_tools(security);

    let formatted = tools_to_openai_format(&tools);

    assert!(!formatted.is_empty());

    for tool_json in &formatted {
        assert_eq!(tool_json["type"], "function");
        assert!(tool_json["function"]["name"].is_string());
        assert!(tool_json["function"]["description"].is_string());
        assert!(!tool_json["function"]["name"].as_str().unwrap().is_empty());
    }

    let names: Vec<&str> =
        formatted.iter().filter_map(|t| t["function"]["name"].as_str()).collect();

    assert!(names.contains(&"bash"));
    assert!(names.contains(&"file_read"));
    assert!(names.contains(&"file_edit"));
}
