use super::*;

#[test]
fn windows_qwen_both_architectures_pin_managed_patch_and_native_entry() {
    let (x64, (_, patch)) = select("qwen", "x86_64").unwrap();
    let Target::Reviewed { artifact } = x64 else { panic!("reviewed x64 ZIP required") };
    assert_eq!(artifact.script.as_deref(), Some("qwen-code/lib/cli-entry.js"));
    assert!(artifact.session_model);
    assert!(!patch.is_empty());
    assert_eq!(artifact.original.len(), 5);
    assert_ne!(
        artifact.contract.files["qwen-code/lib/cli-entry.js"],
        artifact.original["qwen-code/lib/cli-entry.js"]
    );

    let (arm64, (_, patch)) = select("qwen", "aarch64").unwrap();
    let Target::Reviewed { artifact } = arm64 else { panic!("reviewed ARM64 components required") };
    assert!(matches!(artifact.archive_format, ArchiveFormat::Zip));
    assert!(!patch.is_empty());
    assert_eq!(artifact.original.len(), 5);
    assert!(artifact.cli_local && artifact.session_model);
    assert_eq!(artifact.contract.bin, "node-v22.23.4-win-arm64/node.exe");
    assert_eq!(artifact.archive_components.len(), 4);
}
