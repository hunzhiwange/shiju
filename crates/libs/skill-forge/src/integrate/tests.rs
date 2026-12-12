use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use crate::scout::{ScoutResult, ScoutSource};
    use std::fs;

    fn sample_candidate() -> ScoutResult {
        ScoutResult {
            name: "test-skill".into(),
            url: "https://github.com/user/test-skill".into(),
            description: "A test skill for unit tests".into(),
            stars: 42,
            language: Some("Rust".into()),
            updated_at: Some(Utc::now()),
            source: ScoutSource::GitHub,
            owner: "user".into(),
            has_license: true,
        }
    }

    #[tokio::test]
    async fn integrate_creates_files() {
        let tmp = std::env::temp_dir().join("vibewindow-test-integrate");
        let _ = fs::remove_dir_all(&tmp);

        let integrator = Integrator::new(tmp.to_string_lossy().into_owned());
        let c = sample_candidate();
        let path = integrator.integrate(&c).unwrap();

        assert!(path.join("SKILL.toml").exists());
        assert!(path.join("SKILL.md").exists());

        let toml = tokio::fs::read_to_string(path.join("SKILL.toml")).await.unwrap();
        assert!(toml.contains("name = \"test-skill\""));
        assert!(toml.contains("stars = 42"));

        let md = tokio::fs::read_to_string(path.join("SKILL.md")).await.unwrap();
        assert!(md.contains("# test-skill"));
        assert!(md.contains("A test skill for unit tests"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn escape_toml_handles_quotes_and_control_chars() {
        assert_eq!(escape_toml(r#"say "hello""#), r#"say \"hello\""#);
        assert_eq!(escape_toml(r"back\slash"), r"back\\slash");
        assert_eq!(escape_toml("line\nbreak"), "line\\nbreak");
        assert_eq!(escape_toml("tab\there"), "tab\\there");
        assert_eq!(escape_toml("cr\rhere"), "cr\\rhere");
    }

    #[test]
    fn sanitize_rejects_traversal() {
        assert!(sanitize_path_component("..").is_err());
        assert!(sanitize_path_component("...").is_err());
        assert!(sanitize_path_component("").is_err());
        assert!(sanitize_path_component("  ").is_err());
    }

    #[test]
    fn sanitize_replaces_separators() {
        let s = sanitize_path_component("foo/bar\\baz\0qux").unwrap();
        assert!(!s.contains('/'));
        assert!(!s.contains('\\'));
        assert!(!s.contains('\0'));
        assert_eq!(s, "foo_bar_baz_qux");
    }

    #[test]
    fn sanitize_trims_dots() {
        let s = sanitize_path_component(".hidden.").unwrap();
        assert_eq!(s, "hidden");
    }
}

fn candidate_with_missing_optional_fields() -> crate::scout::ScoutResult {
    crate::scout::ScoutResult {
        name: "quoted\"skill".into(),
        url: "https://github.com/user/quoted".into(),
        description: "Line one\nLine two".into(),
        stars: 7,
        language: None,
        updated_at: None,
        source: crate::scout::ScoutSource::GitHub,
        owner: "user".into(),
        has_license: false,
    }
}

#[test]
fn generate_toml_uses_defaults_and_escapes_strings() {
    let integrator = Integrator::new("unused".to_string());
    let toml = integrator.generate_toml(&candidate_with_missing_optional_fields());

    assert!(toml.contains("name = \"quoted\\\"skill\""));
    assert!(toml.contains("description = \"Line one\\nLine two\""));
    assert!(toml.contains("language = \"unknown\""));
    assert!(toml.contains("license = false"));
    assert!(toml.contains("updated_at = \"unknown\""));
}

#[test]
fn generate_md_uses_unknowns_for_missing_metadata() {
    let integrator = Integrator::new("unused".to_string());
    let md = integrator.generate_md(&candidate_with_missing_optional_fields());

    assert!(md.contains("# quoted\"skill"));
    assert!(md.contains("**Language**: unknown"));
    assert!(md.contains("**License**: unknown"));
    assert!(md.contains("Line one\nLine two"));
}

#[test]
fn integrate_replaces_separators_in_skill_directory_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let integrator = Integrator::new(dir.path().to_string_lossy().to_string());
    let mut candidate = candidate_with_missing_optional_fields();
    candidate.name = "one/two\\three".to_string();

    let path = integrator.integrate(&candidate).unwrap();

    assert_eq!(path.file_name().and_then(|name| name.to_str()), Some("one_two_three"));
    assert!(path.join("SKILL.toml").is_file());
    assert!(path.join("SKILL.md").is_file());
}

#[test]
fn integrate_reports_skill_directory_creation_failure_with_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let output_file = dir.path().join("output-file");
    std::fs::write(&output_file, "occupied").unwrap();
    let integrator = Integrator::new(output_file.to_string_lossy().to_string());

    let error = integrator
        .integrate(&candidate_with_missing_optional_fields())
        .expect_err("a file cannot contain a skill directory");

    assert!(error.to_string().contains("Failed to create dir"));
    assert!(error.to_string().contains("quoted\"skill"));
}

#[test]
fn integrate_reports_toml_write_failure_with_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let skill_dir = dir.path().join("quoted\"skill");
    std::fs::create_dir_all(skill_dir.join("SKILL.toml")).unwrap();
    let integrator = Integrator::new(dir.path().to_string_lossy().to_string());

    let error = integrator
        .integrate(&candidate_with_missing_optional_fields())
        .expect_err("a directory cannot be overwritten by TOML content");

    assert!(error.to_string().contains("Failed to write"));
    assert!(error.to_string().contains("SKILL.toml"));
}

#[test]
fn integrate_reports_markdown_write_failure_with_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    let skill_dir = dir.path().join("quoted\"skill");
    std::fs::create_dir_all(skill_dir.join("SKILL.md")).unwrap();
    let integrator = Integrator::new(dir.path().to_string_lossy().to_string());

    let error = integrator
        .integrate(&candidate_with_missing_optional_fields())
        .expect_err("a directory cannot be overwritten by Markdown content");

    assert!(error.to_string().contains("Failed to write"));
    assert!(error.to_string().contains("SKILL.md"));
    assert!(skill_dir.join("SKILL.toml").is_file());
}
