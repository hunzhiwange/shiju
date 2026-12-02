use std::{fs, path::Path};

use serde_json::Value;

const TOOL_ARGUMENTS: &str = concat!(
    "/hosts/aarch64-apple-darwin/scenario/cases/0/expected/turns/0/requests/0/frames/0",
    "/choices/0/delta/tool_calls/0/function/arguments",
);
const PROBE: &str = "droid-bound-probe.txt";
const MARKER: &str = "DROID_BOUND_TOOL_RESULT";

pub(super) fn prepare(workspace: &Path) -> std::io::Result<()> {
    fs::write(workspace.join(PROBE), MARKER)
}

pub(super) fn resolve_tool_path(bytes: &[u8], workspace: &Path) -> Result<Vec<u8>, &'static str> {
    if !workspace.is_absolute() {
        return Err("Droid Read requires an absolute workspace path");
    }
    let mut fixture: Value = serde_json::from_slice(bytes).map_err(|_| "invalid Droid fixture")?;
    let wire = fixture.pointer_mut(TOOL_ARGUMENTS).ok_or("missing Droid Read arguments")?;
    let mut arguments: Value =
        serde_json::from_str(wire.as_str().ok_or("invalid Droid Read arguments")?)
            .map_err(|_| "invalid Droid Read arguments")?;
    if arguments["file_path"] != "__DROID_BOUND_READ_PATH__" {
        return Err("missing Droid Read path placeholder");
    }
    let path = workspace.join(PROBE);
    arguments["file_path"] = path.to_str().ok_or("Droid Read path is not UTF-8")?.into();
    *wire = arguments.to_string().into();
    serde_json::to_vec(&fixture).map_err(|_| "cannot serialize Droid fixture")
}

#[test]
fn droid_macos_fixture_resolves_native_read_and_requires_only_selection_on_intel() {
    let bytes = include_bytes!("../fixtures/acp-model-connections/macos/droid.json");
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("Droid 工具");
    fs::create_dir(&workspace).unwrap();
    prepare(&workspace).unwrap();
    assert!(resolve_tool_path(bytes, Path::new("relative")).is_err());
    let resolved = resolve_tool_path(bytes, &workspace).unwrap();
    let card = super::parse_card(&resolved, "macos", "droid").unwrap();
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
    assert!(super::parse_card(&serde_json::to_vec(&fixture).unwrap(), "macos", "droid").is_err());
}
