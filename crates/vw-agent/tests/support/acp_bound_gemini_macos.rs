use base64::{Engine, engine::general_purpose::STANDARD};
use std::{fs, io, path::Path};

pub(super) fn prepare(workspace: &Path) -> io::Result<()> {
    let image = STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC")
        .expect("embedded Gemini fixture PNG");
    fs::write(workspace.join("gemini-bound-probe.png"), image)?;
    fs::write(workspace.join("gemini-bound-probe.txt"), "GEMINI_BOUND_TEXT_FILE\n")
}

#[test]
fn gemini_macos_card_contract() {
    let bytes = include_bytes!("../fixtures/acp-model-connections/macos/gemini.json");
    let card = super::parse_card(bytes, "macos", "gemini").unwrap();
    let arm = &card.hosts["aarch64-apple-darwin"];
    assert!(arm.runtime.is_some());
    let intel = &card.hosts["x86_64-apple-darwin"];
    assert!(intel.runtime.is_none());

    let mut card: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    card["hosts"]["x86_64-apple-darwin"]["scenario"]["cases"][0]["expected"]["phase"] =
        "chat".into();
    assert!(super::parse_card(&serde_json::to_vec(&card).unwrap(), "macos", "gemini").is_err());
}
