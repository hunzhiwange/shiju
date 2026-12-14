use super::*;

#[test]
fn integration_category_all_includes_every_variant_once() {
    let all = IntegrationCategory::all();
    assert_eq!(all.len(), 9);

    let labels: Vec<&str> = all.iter().map(|cat| cat.label()).collect();
    assert!(labels.contains(&"Chat Providers"));
    assert!(labels.contains(&"AI Models"));
    assert!(labels.contains(&"Productivity"));
    assert!(labels.contains(&"Music & Audio"));
    assert!(labels.contains(&"Smart Home"));
    assert!(labels.contains(&"Tools & Automation"));
    assert!(labels.contains(&"Media & Creative"));
    assert!(labels.contains(&"Social"));
    assert!(labels.contains(&"Platforms"));
}

#[test]
fn handle_command_info_is_case_insensitive_for_known_integrations() {
    let config = Config::default();
    let first_name = registry::all_integrations()
        .first()
        .expect("registry should define at least one integration")
        .name
        .to_lowercase();

    let result = handle_command(IntegrationCommands::Info { name: first_name }, &config);

    assert!(result.is_ok());
}

#[test]
fn handle_command_info_returns_error_for_unknown_integration() {
    let config = Config::default();
    let result = handle_command(
        IntegrationCommands::Info { name: "definitely-not-a-real-integration".into() },
        &config,
    );

    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(err.contains("Unknown integration"));
}

#[test]
fn list_all_integrations_succeeds() {
    let config = Config::default();
    let result =
        handle_command(IntegrationCommands::List { category: None, status: None }, &config);
    assert!(result.is_ok());
}

#[test]
fn list_with_category_filter_succeeds() {
    let config = Config::default();
    let result = handle_command(
        IntegrationCommands::List { category: Some("chat".into()), status: None },
        &config,
    );
    assert!(result.is_ok());
}

#[test]
fn list_with_status_filter_succeeds() {
    let config = Config::default();
    let result = handle_command(
        IntegrationCommands::List { category: None, status: Some("available".into()) },
        &config,
    );
    assert!(result.is_ok());
}

#[test]
fn list_with_invalid_category_fails() {
    let config = Config::default();
    let result = handle_command(
        IntegrationCommands::List { category: Some("nonexistent".into()), status: None },
        &config,
    );
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("Unknown category"));
}

#[test]
fn list_with_invalid_status_fails() {
    let config = Config::default();
    let result = handle_command(
        IntegrationCommands::List { category: None, status: Some("bogus".into()) },
        &config,
    );
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("Unknown status"));
}

#[test]
fn search_finds_matching_integrations() {
    let config = Config::default();
    let result = handle_command(IntegrationCommands::Search { query: "dingtalk".into() }, &config);
    assert!(result.is_ok());
}

#[test]
fn search_no_match_succeeds() {
    let config = Config::default();
    let result =
        handle_command(IntegrationCommands::Search { query: "zzz-no-match-zzz".into() }, &config);
    assert!(result.is_ok());
}

#[test]
fn parse_category_filter_covers_all_aliases() {
    assert!(parse_category_filter("chat").is_some());
    assert!(parse_category_filter("ai").is_some());
    assert!(parse_category_filter("models").is_some());
    assert!(parse_category_filter("productivity").is_some());
    assert!(parse_category_filter("music").is_some());
    assert!(parse_category_filter("smart-home").is_some());
    assert!(parse_category_filter("tools").is_some());
    assert!(parse_category_filter("media").is_some());
    assert!(parse_category_filter("social").is_some());
    assert!(parse_category_filter("platform").is_some());
    assert!(parse_category_filter("bogus").is_none());
}

#[test]
fn parse_status_filter_covers_all_aliases() {
    assert!(parse_status_filter("active").is_some());
    assert!(parse_status_filter("available").is_some());
    assert!(parse_status_filter("coming-soon").is_some());
    assert!(parse_status_filter("soon").is_some());
    assert!(parse_status_filter("bogus").is_none());
}
