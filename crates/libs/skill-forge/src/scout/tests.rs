use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    #[test]
    fn scout_source_from_str() {
        assert_eq!("github".parse::<ScoutSource>().unwrap(), ScoutSource::GitHub);
        assert_eq!("GitHub".parse::<ScoutSource>().unwrap(), ScoutSource::GitHub);
        assert_eq!("clawhub".parse::<ScoutSource>().unwrap(), ScoutSource::ClawHub);
        assert_eq!("huggingface".parse::<ScoutSource>().unwrap(), ScoutSource::HuggingFace);
        assert_eq!("hf".parse::<ScoutSource>().unwrap(), ScoutSource::HuggingFace);
        assert_eq!("unknown".parse::<ScoutSource>().unwrap(), ScoutSource::GitHub);
    }

    #[test]
    fn dedup_removes_duplicates() {
        let mut results = vec![
            ScoutResult {
                name: "a".into(),
                url: "https://github.com/x/a".into(),
                description: String::new(),
                stars: 10,
                language: None,
                updated_at: None,
                source: ScoutSource::GitHub,
                owner: "x".into(),
                has_license: true,
            },
            ScoutResult {
                name: "a-dup".into(),
                url: "https://github.com/x/a".into(),
                description: String::new(),
                stars: 10,
                language: None,
                updated_at: None,
                source: ScoutSource::GitHub,
                owner: "x".into(),
                has_license: true,
            },
            ScoutResult {
                name: "b".into(),
                url: "https://github.com/x/b".into(),
                description: String::new(),
                stars: 5,
                language: None,
                updated_at: None,
                source: ScoutSource::GitHub,
                owner: "x".into(),
                has_license: false,
            },
        ];

        dedup(&mut results);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].name, "a");
        assert_eq!(results[1].name, "b");
    }

    #[test]
    fn parse_github_items() {
        let json = serde_json::json!({
            "total_count": 1,
            "items": [
                {
                    "name": "cool-skill",
                    "html_url": "https://github.com/user/cool-skill",
                    "description": "A cool skill",
                    "stargazers_count": 42,
                    "language": "Rust",
                    "updated_at": "2026-01-15T10:00:00Z",
                    "owner": { "login": "user" },
                    "license": { "spdx_id": "MIT" }
                }
            ]
        });

        let items = GitHubScout::parse_items(&json);

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "cool-skill");
        assert_eq!(items[0].stars, 42);
        assert!(items[0].has_license);
        assert_eq!(items[0].owner, "user");
    }

    #[test]
    fn urlencoding_works() {
        assert_eq!(urlencoding("hello world"), "hello+world");
        assert_eq!(urlencoding("a&b#c"), "a%26b%23c");
    }
}

#[test]
fn parse_items_uses_defaults_and_skips_incomplete_entries() {
    let json = serde_json::json!({
        "items": [
            {
                "name": "minimal",
                "html_url": "https://github.com/user/minimal",
                "description": null,
                "stargazers_count": null,
                "language": null,
                "updated_at": "not-a-date",
                "owner": {},
                "license": null
            },
            {
                "name": "missing-url"
            }
        ]
    });

    let items = GitHubScout::parse_items(&json);

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "minimal");
    assert_eq!(items[0].description, "");
    assert_eq!(items[0].stars, 0);
    assert!(items[0].language.is_none());
    assert!(items[0].updated_at.is_none());
    assert_eq!(items[0].owner, "unknown");
    assert!(!items[0].has_license);
}

#[test]
fn parse_items_returns_empty_without_items_array() {
    assert!(GitHubScout::parse_items(&serde_json::json!({})).is_empty());
    assert!(GitHubScout::parse_items(&serde_json::json!({"items": "nope"})).is_empty());
}

#[test]
fn github_scout_uses_default_queries() {
    let scout = GitHubScout::new(None);

    assert_eq!(scout.queries, vec!["vibewindow skill", "ai agent skill"]);
}

#[test]
fn github_scout_accepts_valid_token_without_changing_queries() {
    let scout = GitHubScout::new(Some("test-token".to_string()));

    assert_eq!(scout.queries, vec!["vibewindow skill", "ai agent skill"]);
}

#[test]
fn github_scout_rejects_invalid_header_value_without_panicking() {
    let scout = GitHubScout::new(Some("line\nbreak".to_string()));

    assert_eq!(scout.queries, vec!["vibewindow skill", "ai agent skill"]);
}
