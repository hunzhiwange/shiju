use std::path::PathBuf;

use super::*;
use crate::V3TokenUsage;

fn fixture() -> V3SessionDisplayData {
    V3SessionDisplayData {
        version: "0.4.0".to_string(),
        cwd: PathBuf::from("/workspace/vibe-window"),
        gateway_endpoint: "127.0.0.1:34112".to_string(),
        model: "openai/gpt-5.6".to_string(),
        permissions: "Plan · workspace write".to_string(),
        session_id: Some("session-14".to_string()),
        session_title: Some("Port welcome surfaces".to_string()),
        token_usage: V3TokenUsage { input: 1_024, output: 512, cached: 128, reasoning: 64 },
        resumed: true,
    }
}

#[test]
fn status_indicator_card_uses_vibe_data_without_service_limits() {
    let cell = StatusHistoryCell::new(fixture());
    let rendered = cell
        .display_lines(80)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(rendered);
}

#[test]
fn status_indicator_card_folds_at_narrow_width() {
    let cell = StatusHistoryCell::new(fixture());
    let rendered = cell
        .display_lines(36)
        .into_iter()
        .map(|line| line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(rendered);
}
