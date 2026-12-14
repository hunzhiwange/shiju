use serde_json::json;
use vw_acp::{
    is_prompt_input, merge_prompt_source_with_text, parse_prompt_source, prompt_to_display_text,
    text_prompt,
};

#[test]
fn parse_prompt_source_returns_text_prompt_for_plain_text() {
    let prompt = parse_prompt_source("  hello ACP  ").unwrap();

    assert_eq!(prompt, text_prompt("hello ACP"));
}

#[test]
fn parse_prompt_source_parses_structured_prompt_blocks() {
    let prompt = parse_prompt_source(
        r#"[
            {"type":"text","text":"Hello"},
            {"type":"resource_link","uri":"file:///tmp/demo.txt","name":"Demo file"},
            {"type":"resource","resource":{"uri":"file:///tmp/note.md","text":"Embedded note"}}
        ]"#,
    )
    .unwrap();

    assert_eq!(prompt_to_display_text(&prompt), "Hello\n\nDemo file\n\nEmbedded note");
}

#[test]
fn parse_prompt_source_reports_invalid_structured_prompt() {
    let error = parse_prompt_source(
        r#"[
            {"type":"image","mimeType":"text/plain","data":"aGVsbG8="}
        ]"#,
    )
    .unwrap_err();

    assert_eq!(error.to_string(), "prompt[0] image block mimeType must start with image/");
}

#[test]
fn merge_prompt_source_with_text_appends_trimmed_text() {
    let prompt =
        merge_prompt_source_with_text(r#"[{"type":"text","text":"Hello"}]"#, "  World  ").unwrap();

    assert_eq!(prompt_to_display_text(&prompt), "Hello\n\nWorld");
}

#[test]
fn is_prompt_input_validates_supported_blocks() {
    let valid = json!([
        {"type":"text","text":"Hello"},
        {"type":"resource_link","uri":"file:///tmp/demo.txt","name":"demo.txt"}
    ]);
    let invalid = json!([
        {"type":"resource","resource":{"text":"Missing uri"}}
    ]);

    assert!(is_prompt_input(&valid));
    assert!(!is_prompt_input(&invalid));
}
