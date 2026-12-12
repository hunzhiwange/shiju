use super::super::*;
use agent_memory::MemoryCategory;
use std::path::Path;

#[test]
fn parse_structured_markdown_line() {
    let line = "**user_pref**: likes Rust";
    let parsed = parse_structured_memory_line(line).unwrap();
    assert_eq!(parsed.0, "user_pref");
    assert_eq!(parsed.1, "likes Rust");
}

#[test]
fn parse_unstructured_markdown_generates_key() {
    let entries = parse_markdown_file(
        Path::new("/tmp/MEMORY.md"),
        "- plain note",
        MemoryCategory::Core,
        "core",
    );
    assert_eq!(entries.len(), 1);
    assert!(entries[0].key.starts_with("openclaw_core_"));
    assert_eq!(entries[0].content, "plain note");
}

#[test]
fn parse_category_handles_all_variants() {
    assert_eq!(parse_category("core"), MemoryCategory::Core);
    assert_eq!(parse_category("daily"), MemoryCategory::Daily);
    assert_eq!(parse_category("conversation"), MemoryCategory::Conversation);
    assert_eq!(parse_category(""), MemoryCategory::Core);
    assert_eq!(parse_category("custom_type"), MemoryCategory::Custom("custom_type".to_string()));
}

#[test]
fn parse_category_case_insensitive() {
    assert_eq!(parse_category("CORE"), MemoryCategory::Core);
    assert_eq!(parse_category("Daily"), MemoryCategory::Daily);
    assert_eq!(parse_category("CONVERSATION"), MemoryCategory::Conversation);
}

#[test]
fn normalize_key_handles_empty_string() {
    let key = normalize_key("", 42);
    assert_eq!(key, "openclaw_42");
}

#[test]
fn normalize_key_trims_whitespace() {
    let key = normalize_key("  my_key  ", 0);
    assert_eq!(key, "my_key");
}

#[test]
fn parse_structured_markdown_rejects_empty_key() {
    assert!(parse_structured_memory_line("****:value").is_none());
}

#[test]
fn parse_structured_markdown_rejects_empty_value() {
    assert!(parse_structured_memory_line("**key**:").is_none());
}

#[test]
fn parse_structured_markdown_rejects_no_stars() {
    assert!(parse_structured_memory_line("key: value").is_none());
}

#[test]
fn markdown_entries_are_sorted_for_deterministic_order() {
    let source = tempfile::TempDir::new().unwrap();
    let memory_dir = source.path().join("memory");
    std::fs::create_dir_all(&memory_dir).unwrap();
    std::fs::write(memory_dir.join("b.md"), "- b note").unwrap();
    std::fs::write(memory_dir.join("a.md"), "- a note").unwrap();

    let entries = read_openclaw_markdown_entries(source.path()).unwrap();
    let keys: Vec<String> = entries.into_iter().map(|entry| entry.key).collect();

    assert_eq!(keys, vec!["openclaw_a_1", "openclaw_b_1"]);
}
