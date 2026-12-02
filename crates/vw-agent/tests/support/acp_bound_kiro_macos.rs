use std::{fs, path::Path};

use serde_json::{Value, json};

const SCENARIOS: &str = "/hosts/aarch64-apple-darwin/scenario/cases";
const FIRST_FRAMES: &str = "/expected/turns/0/requests/0/frames";
const PROBE: &str = "kiro-bound-probe.txt";
const MARKER: &str = "KIRO_BOUND_TOOL_RESULT";
const PLACEHOLDER: &str = "__KIRO_BOUND_READ_PATH__";
const ARGUMENTS: [&str; 3] = ["/delta", "/item/arguments", "/response/output/0/arguments"];

pub(super) fn prepare(workspace: &Path) -> std::io::Result<()> {
    fs::write(workspace.join(PROBE), MARKER)
}

pub(super) fn resolve_tool_path(bytes: &[u8], workspace: &Path) -> Result<Vec<u8>, &'static str> {
    if !workspace.is_absolute() {
        return Err("Kiro read_file requires an absolute fixture path");
    }
    let path = workspace.join(PROBE);
    let path = path.to_str().ok_or("Kiro fixture path is not UTF-8")?;
    let placeholder = json!({"path": PLACEHOLDER}).to_string();
    let arguments = json!({"path": path}).to_string();
    let mut fixture: Value = serde_json::from_slice(bytes).map_err(|_| "invalid Kiro fixture")?;
    let cases = fixture
        .pointer_mut(SCENARIOS)
        .and_then(Value::as_array_mut)
        .ok_or("missing Apple silicon Kiro cases")?;
    for case in cases.iter_mut().filter(|case| case["expected"]["outcome"] == "reply") {
        let frames = case
            .pointer_mut(FIRST_FRAMES)
            .and_then(Value::as_array_mut)
            .ok_or("missing Kiro read_file SSE events")?;
        let mut replaced = 0;
        for frame in frames {
            for pointer in ARGUMENTS {
                if let Some(value) = frame.pointer_mut(pointer)
                    && value.as_str() == Some(placeholder.as_str())
                {
                    *value = arguments.clone().into();
                    replaced += 1;
                }
            }
        }
        if replaced != 3 {
            return Err("missing Kiro read_file path in the delta, final item or terminal event");
        }
    }
    serde_json::to_vec(&fixture).map_err(|_| "cannot serialize Kiro fixture")
}

#[test]
fn kiro_macos_fixture_binds_read_to_the_isolated_workspace() {
    let bytes = include_bytes!("../fixtures/acp-model-connections/macos/kiro.json");
    let stage = tempfile::tempdir().unwrap();
    let workspace = stage.path().join("Kiro 工具");
    fs::create_dir(&workspace).unwrap();
    prepare(&workspace).unwrap();
    let resolved = resolve_tool_path(bytes, &workspace).unwrap();
    let card = super::parse_card(&resolved, "macos", "kiro").unwrap();
    assert!(card.hosts["aarch64-apple-darwin"].runtime.is_some());
    assert!(card.hosts["x86_64-apple-darwin"].runtime.is_none());
    assert!(resolve_tool_path(bytes, Path::new("relative")).is_err());
    let fixture: Value = serde_json::from_slice(&resolved).unwrap();
    let cases = fixture.pointer(SCENARIOS).unwrap().as_array().unwrap();
    let replies: Vec<_> =
        cases.iter().filter(|case| case["expected"]["outcome"] == "reply").collect();
    assert_eq!(replies.len(), 2);
    for case in replies {
        let frames = case.pointer(FIRST_FRAMES).unwrap().as_array().unwrap();
        let payloads: Vec<Value> = frames
            .iter()
            .flat_map(|frame| {
                ARGUMENTS.into_iter().filter_map(move |pointer| frame.pointer(pointer))
            })
            .filter_map(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(|value| serde_json::from_str(value).unwrap())
            .collect();
        assert_eq!(payloads.len(), 3);
        for args in payloads {
            let path = Path::new(args["path"].as_str().unwrap());
            assert_eq!(path, workspace.join(PROBE).as_path());
            assert_eq!(fs::read_to_string(path).unwrap(), MARKER);
        }
    }
}
