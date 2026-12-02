use std::{fs, path::Path};

use serde_json::{Value, json};

const TOOL_ARGUMENTS: &str = concat!(
    "/hosts/aarch64-apple-darwin/scenario/cases/0/expected/turns/0/requests/0/frames/0",
    "/choices/0/delta/tool_calls/0/function/arguments",
);
const PROBE: &str = "qoder-bound-probe.txt";
const MARKER: &str = "QODER_BOUND_TOOL_RESULT";
const PLACEHOLDER: &str = "__QODER_BOUND_READ_PATH__";

pub(super) fn prepare(workspace: &Path) -> std::io::Result<()> {
    fs::write(workspace.join(PROBE), MARKER)
}

pub(super) fn resolve_tool_path(bytes: &[u8], workspace: &Path) -> Result<Vec<u8>, &'static str> {
    if !workspace.is_absolute() {
        return Err("Qoder Read requires an absolute workspace path");
    }
    let mut fixture: Value = serde_json::from_slice(bytes).map_err(|_| "invalid Qoder fixture")?;
    let wire = fixture.pointer_mut(TOOL_ARGUMENTS).ok_or("missing Qoder Read arguments")?;
    let mut arguments: Value =
        serde_json::from_str(wire.as_str().ok_or("invalid Qoder Read arguments")?)
            .map_err(|_| "invalid Qoder Read arguments")?;
    if arguments != json!({"file_path": PLACEHOLDER}) {
        return Err("missing Qoder Read path placeholder");
    }
    let path = workspace.join(PROBE);
    arguments["file_path"] = path.to_str().ok_or("Qoder fixture path is not UTF-8")?.into();
    *wire = arguments.to_string().into();
    serde_json::to_vec(&fixture).map_err(|_| "cannot serialize Qoder fixture")
}

#[test]
fn qoder_macos_fixture_resolves_read_and_restricts_intel_to_selection() {
    let bytes = include_bytes!("../fixtures/acp-model-connections/macos/qoder.json");
    let stage = tempfile::tempdir().unwrap();
    let workspace = super::fixture_workspace(stage.path(), "macos", "qoder").join("Qoder 工具");
    fs::create_dir_all(&workspace).unwrap();
    prepare(&workspace).unwrap();
    assert!(resolve_tool_path(bytes, Path::new("relative")).is_err());

    let resolved = resolve_tool_path(bytes, &workspace).unwrap();
    let card = super::parse_card(&resolved, "macos", "qoder").unwrap();
    assert!(card.hosts["aarch64-apple-darwin"].runtime.is_some());
    assert!(card.hosts["x86_64-apple-darwin"].runtime.is_none());
    let mut fixture: Value = serde_json::from_slice(&resolved).unwrap();
    let arguments: Value =
        serde_json::from_str(fixture.pointer(TOOL_ARGUMENTS).unwrap().as_str().unwrap()).unwrap();
    let path = Path::new(arguments["file_path"].as_str().unwrap());
    assert_eq!(path, workspace.join(PROBE).as_path());
    assert_eq!(fs::read_to_string(path).unwrap(), MARKER);

    fixture["hosts"]["x86_64-apple-darwin"]["scenario"]["cases"][0]["expected"]["phase"] =
        "chat".into();
    assert!(super::parse_card(&serde_json::to_vec(&fixture).unwrap(), "macos", "qoder").is_err());
}
