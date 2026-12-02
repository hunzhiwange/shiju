use std::{fs, path::Path};

use serde_json::Value;

const TOOL_ARGUMENTS: &str = concat!(
    "/hosts/aarch64-apple-darwin/scenario/cases/0/expected/turns/0/requests/0/frames/0",
    "/choices/0/delta/tool_calls/0/function/arguments",
);
const PROBE: &str = "deepagents-bound-probe.txt";
const MARKER: &str = "DEEPAGENTS_BOUND_TOOL_RESULT";

pub(super) fn prepare(workspace: &Path) -> std::io::Result<()> {
    fs::write(workspace.join(PROBE), MARKER)
}

pub(super) fn resolve_tool_path(bytes: &[u8], workspace: &Path) -> Result<Vec<u8>, &'static str> {
    if !workspace.is_absolute() {
        return Err("DeepAgents requires an absolute host file path");
    }
    let mut fixture: Value = serde_json::from_slice(bytes).map_err(|_| "invalid fixture JSON")?;
    let wire_arguments = fixture.pointer_mut(TOOL_ARGUMENTS).ok_or("missing tool call arguments")?;
    let mut arguments: Value =
        serde_json::from_str(wire_arguments.as_str().ok_or("tool arguments must be a string")?)
            .map_err(|_| "invalid tool arguments")?;
    if arguments["file_path"] != "__DEEPAGENTS_BOUND_READ_PATH__" {
        return Err("missing isolated read path placeholder");
    }
    let path = workspace.join(PROBE);
    arguments["file_path"] = path.to_str().ok_or("fixture path is not UTF-8")?.into();
    *wire_arguments = arguments.to_string().into();
    serde_json::to_vec(&fixture).map_err(|_| "cannot serialize resolved fixture")
}

#[test]
fn deepagents_fixture_preserves_native_binding_and_host_read_contract() {
    let bytes = include_bytes!("../fixtures/acp-model-connections/macos/deepagents.json");
    let card = super::parse_card(bytes, "macos", "deepagents").expect("DeepAgents fixture schema");
    assert_eq!(
        card.hosts.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64-apple-darwin", "x86_64-apple-darwin"]
    );

    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace with spaces").join("工具");
    fs::create_dir_all(&workspace).unwrap();
    prepare(&workspace).unwrap();
    let bytes = resolve_tool_path(bytes, &workspace).unwrap();
    super::parse_card(&bytes, "macos", "deepagents").expect("resolved DeepAgents fixture schema");
    let fixture: Value = serde_json::from_slice(&bytes).unwrap();
    let arguments: Value =
        serde_json::from_str(fixture.pointer(TOOL_ARGUMENTS).unwrap().as_str().unwrap()).unwrap();
    let path = Path::new(arguments["file_path"].as_str().unwrap());
    assert_eq!(path, workspace.join(PROBE).as_path());
    assert_eq!(fs::read_to_string(path).unwrap(), MARKER);

    let arm = &fixture["hosts"]["aarch64-apple-darwin"]["scenario"]["cases"];
    assert_eq!(arm[0]["expected"]["outcome"], "reply");
    assert_eq!(arm[1]["expected"]["phase"], "selection");
    let intel = fixture["hosts"]["x86_64-apple-darwin"]["scenario"]["cases"].as_array().unwrap();
    assert_eq!(intel.len(), 2);
    for case in intel {
        assert_eq!(case["expected"]["outcome"], "reject");
        assert_eq!(case["expected"]["phase"], "selection");
    }
}
