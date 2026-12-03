use super::*;

#[test]
fn codex_oauth_catalog_keeps_only_listed_valid_model_slugs() {
    let body = br#"{"models":[
        {"slug":"gpt-6.2-sol","visibility":"list","supported_in_api":true},
        {"slug":"codex-only","visibility":"list","supported_in_api":false},
        {"slug":"gpt-6.2-sol","visibility":"list"},
        {"slug":"hidden","visibility":"hide","supported_in_api":true},
        {"slug":"bad/model","visibility":"list","supported_in_api":true}
    ]}"#;
    assert_eq!(
        model_ids(body).unwrap(),
        BTreeSet::from(["codex-only".into(), "gpt-6.2-sol".into()])
    );
    assert!(model_ids(br#"{"models":[{"slug":"missing-visibility"}]}"#).is_err());
    assert!(model_ids(br#"{"models":[]}"#).unwrap().is_empty());
}
