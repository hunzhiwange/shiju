use super::*;
use sha2::{Digest, Sha256};

#[test]
fn windows_acp_contract_includes_each_registered_key_and_no_aliases() {
    let keys = crate::agent_registry::built_in_agent_specs().into_keys().collect::<Vec<_>>();
    assert_eq!(WINDOWS_CONTRACTS.len(), 43);
    assert_eq!(
        keys,
        WINDOWS_CONTRACTS.iter().map(|(key, _, _)| (*key).to_owned()).collect::<Vec<_>>()
    );

    for (key, _, _) in WINDOWS_CONTRACTS {
        for arch in ["x86_64", "aarch64"] {
            let (target, _) = select(key, arch).unwrap();
            assert_eq!(matches!(target, Target::AuthenticatedHost), *key == "employee-acp");
        }
    }
    assert!(select("unknown", "x86_64").is_err());
    assert!(select("glm-acp-agent", "x86").is_err());
}

#[test]
fn windows_acp_contract_keeps_glm_windows_identity_out_of_unix_contracts() {
    let baseline = super::super::contract("glm-acp-agent").unwrap();
    assert_eq!(baseline.bin, "dist/index.js");
    assert_eq!(baseline.version, "1.17.1");
    let base: serde_json::Value = serde_json::from_str(super::super::CONTRACTS).unwrap();
    for (path, digest) in base["glm-acp-agent"]["files"].as_object().unwrap() {
        if !super::super::LINUX_GNU {
            assert_eq!(digest.as_str(), baseline.files.get(path).map(String::as_str));
        }
    }
    for arch in ["x86_64", "aarch64"] {
        assert!(matches!(select("glm-acp-agent", arch).unwrap().0, Target::GlmCompat));
    }
}

#[test]
fn windows_antigravity_contract_keeps_both_native_model_sources_on_the_pinned_entry() {
    for arch in ["x86_64", "aarch64"] {
        let (Target::Reviewed { artifact }, _) = select("antigravity", arch).unwrap() else {
            panic!("missing Antigravity artifact for {arch}");
        };
        assert!(artifact.cli_local && artifact.session_model);
        assert!(matches!(artifact.archive_format, ArchiveFormat::Pe));
        assert_eq!(artifact.contract.version, "1.5.27");
        assert_eq!(artifact.contract.bin, "agy.exe");
        assert_eq!(artifact.args, ["acp"]);
        assert_eq!(artifact.contract.files["agy.exe"], artifact.archive_sha256);
    }
}

fn pe_fixture(arch: &str) -> Vec<u8> {
    let mut exe = vec![0; 128];
    exe[..2].copy_from_slice(b"MZ");
    exe[60..64].copy_from_slice(&64u32.to_le_bytes());
    exe[64..68].copy_from_slice(b"PE\0\0");
    exe[68..70].copy_from_slice(&machine(arch).unwrap().to_le_bytes());
    exe[84..86].copy_from_slice(&2u16.to_le_bytes());
    exe[86..88].copy_from_slice(&2u16.to_le_bytes());
    exe[88..90].copy_from_slice(&0x20bu16.to_le_bytes());
    exe
}

fn fixture(bytes: &[u8]) -> NativeArtifact {
    reviewed_fixture(serde_json::json!({
        "status": "reviewed",
        "package": "fixture",
        "version": "1.0.0",
        "layout": "standalone",
        "bin": "bin/fixture.exe",
        "args": ["--acp"],
        "cli_local": true,
        "session_model": true,
        "archive_url": "https://example.invalid/fixture.zip",
        "archive_sha256": "a".repeat(64),
        "files": {"bin/fixture.exe": hex::encode(Sha256::digest(bytes))},
    }))
}

fn reviewed_fixture(contract: serde_json::Value) -> NativeArtifact {
    let target = serde_json::from_value(contract).unwrap();
    let Target::Reviewed { artifact } = target else {
        panic!("reviewed fixture did not select a native installer");
    };
    *artifact
}

fn raw_pe_contract(bytes: &[u8]) -> serde_json::Value {
    let hash = hex::encode(Sha256::digest(bytes));
    serde_json::json!({
        "status": "reviewed",
        "package": "fixture",
        "version": "1.0.0",
        "layout": "standalone",
        "bin": "fixture.exe",
        "args": ["--acp"],
        "archive_format": "pe",
        "archive_url": "https://example.invalid/fixture.exe",
        "archive_size": bytes.len(),
        "archive_sha256": hash,
        "files": {"fixture.exe": hash},
    })
}

#[test]
fn windows_acp_raw_pe_uses_existing_tree_machine_and_command_checks() {
    for (arch, foreign_arch) in [("x86_64", "aarch64"), ("aarch64", "x86_64")] {
        let bytes = pe_fixture(arch);
        let mut artifact = reviewed_fixture(raw_pe_contract(&bytes));
        assert!(artifact.validate(b"").is_ok());
        let runtime = tempfile::tempdir().unwrap();
        let entry = runtime.path().join("fixture.exe");
        std::fs::write(&entry, &bytes).unwrap();
        let reviewed = verify_native(runtime.path(), &artifact, arch).unwrap();
        assert_eq!(reviewed.0, entry.to_str().unwrap());
        assert_eq!(reviewed.1, vec!["--acp".to_owned()]);
        assert!(verify_identity(reviewed.clone(), entry.to_str().unwrap(), Some(&reviewed.1)).is_ok());
        assert!(verify_identity(reviewed, entry.to_str().unwrap(), Some(&[])).is_err());
        assert!(verify_native(runtime.path(), &artifact, foreign_arch).is_err());
        artifact.archive_size = Some(bytes.len() as u64 + 1);
        assert!(verify_native(runtime.path(), &artifact, arch).is_err());
        artifact.archive_size = Some(bytes.len() as u64);
        let mut tampered = bytes;
        *tampered.last_mut().unwrap() ^= 1;
        std::fs::write(&entry, tampered).unwrap();
        assert!(verify_native(runtime.path(), &artifact, arch).is_err());
    }
}

#[test]
fn windows_acp_raw_pe_requires_one_unmodified_root_executable() {
    let valid = raw_pe_contract(&pe_fixture("x86_64"));
    for (field, value) in [
        ("archive_size", serde_json::Value::Null),
        ("archive_size", serde_json::json!(0)),
        ("archive_sha256", serde_json::json!("0".repeat(64))),
        ("engine", serde_json::json!("fixture.exe")),
        ("original", valid["files"].clone()),
        ("patch_sha256", serde_json::json!("0".repeat(64))),
    ] {
        let mut contract = valid.clone();
        contract[field] = value;
        assert!(reviewed_fixture(contract).validate(b"").is_err(), "{field}");
    }
    let hash = valid["archive_sha256"].clone();
    let mut extra = valid.clone();
    extra["files"]["extra.exe"] = hash.clone();
    assert!(reviewed_fixture(extra).validate(b"").is_err());
    let mut nested = valid.clone();
    nested["bin"] = serde_json::json!("bin/fixture.exe");
    nested["files"] = serde_json::json!({"bin/fixture.exe": hash});
    assert!(reviewed_fixture(nested).validate(b"").is_err());
    assert!(reviewed_fixture(valid).validate(b"patch").is_err());
    assert!(matches!(fixture(&[]).archive_format, ArchiveFormat::Zip));
}

#[test]
fn windows_acp_tar_accepts_fixed_sizes_vendor_root_and_unambiguous_names() {
    let bytes = pe_fixture("aarch64");
    let mut contract = raw_pe_contract(&bytes);
    contract["archive_format"] = serde_json::json!("tar_gz");
    contract["archive_unpacked_size"] = serde_json::json!(10_240);
    assert!(reviewed_fixture(contract.clone()).validate(b"").is_ok());
    contract["archive_root"] = serde_json::json!("coco-1.2.46+123-windows-arm64");
    contract["version"] = serde_json::json!("1.2.46+123");
    contract["files"]["resources/Extra Help.txt"] = serde_json::json!("a".repeat(64));
    assert!(reviewed_fixture(contract.clone()).validate(b"").is_ok());
    for (field, value) in [
        ("archive_size", serde_json::Value::Null),
        ("archive_unpacked_size", serde_json::Value::Null),
        ("archive_unpacked_size", serde_json::json!(10_241)),
        ("archive_root", serde_json::json!("../outside")),
        ("archive_root", serde_json::json!("qualifier:stream")),
        ("version", serde_json::json!("1.2.46+123.")),
    ] {
        let mut invalid = contract.clone();
        invalid[field] = value;
        assert!(reviewed_fixture(invalid).validate(b"").is_err(), "{field}");
    }
    for alias in ["Resources/other.txt", "resources", "resources/Aux .txt", "resources/file.txt "] {
        let mut invalid = contract.clone();
        invalid["files"][alias] = serde_json::json!("b".repeat(64));
        assert!(reviewed_fixture(invalid).validate(b"").is_err(), "{alias}");
    }
}

const NODE_SCRIPT: &str = "node_modules/@fixture/adapter/dist/acp.mjs";
const NODE_SCRIPT_BYTES: &[u8] = b"// reviewed adapter";

fn node_contract(node: &[u8]) -> serde_json::Value {
    serde_json::json!({
        "status": "reviewed",
        "layout": "standalone",
        "package": "node-fixture",
        "version": "1.0.0",
        "bin": "runtime/node.exe",
        "script": NODE_SCRIPT,
        "args": ["--acp"],
        "archive_url": "https://example.invalid/fixture.zip",
        "archive_sha256": "a".repeat(64),
        "files": {
            "runtime/node.exe": hex::encode(Sha256::digest(node)),
            (NODE_SCRIPT): hex::encode(Sha256::digest(NODE_SCRIPT_BYTES)),
        }
    })
}

#[test]
fn windows_acp_node_binds_interpreter_absolute_script_and_argument_order() {
    for (arch, other_arch) in [("x86_64", "aarch64"), ("aarch64", "x86_64")] {
        let bytes = pe_fixture(arch);
        let artifact = reviewed_fixture(node_contract(&bytes));
        assert!(artifact.validate(b"").is_ok());
        assert!(!artifact.cli_local && !artifact.session_model);
        let runtime = tempfile::tempdir().unwrap();
        let directory = runtime.path().join("space in path");
        let mut script = directory.clone();
        script.extend(NODE_SCRIPT.split('/'));
        let node = directory.join("runtime").join("node.exe");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::create_dir_all(node.parent().unwrap()).unwrap();
        std::fs::write(&script, NODE_SCRIPT_BYTES).unwrap();
        std::fs::write(&node, &bytes).unwrap();

        let (command, args) = verify_native(&directory, &artifact, arch).unwrap();
        assert_eq!(Path::new(&command), node.as_path());
        assert_eq!(Path::new(&args[0]), script.as_path());
        assert_eq!(&args[1..], &["--acp".to_owned()]);
        let installed = (command.clone(), args.clone());
        assert!(verify_script_identity(installed.clone(), &command, Some(&args)).is_ok());
        assert!(verify_script_identity(installed.clone(), &command, None).is_err());
        assert!(verify_script_identity(installed.clone(), "node.exe", Some(&args)).is_err());
        let mut injected = vec!["--require=other.js".into()];
        injected.extend(args);
        assert!(verify_script_identity(installed.clone(), &command, Some(&injected)).is_err());
        assert!(verify_script_identity(installed, &command, Some(&[NODE_SCRIPT.into(), "--acp".into()])).is_err());
        assert!(verify_native(&directory, &artifact, other_arch).is_err());
        std::fs::write(script, b"replacement script").unwrap();
        assert!(verify_native(&directory, &artifact, arch).is_err());
    }
}

#[test]
fn windows_acp_node_rejects_unpinned_or_unsafe_script_layouts() {
    let valid = node_contract(&pe_fixture("x86_64"));
    for (field, value) in [
        ("archive_format", serde_json::json!("pe")),
        ("script", serde_json::json!("still-unpinned.js")),
        ("script", serde_json::json!("runtime/node.exe")),
        ("bin", serde_json::json!("cmd.exe")),
        ("script", serde_json::Value::Null),
    ] {
        let mut contract = valid.clone();
        contract[field] = value;
        assert!(reviewed_fixture(contract).validate(b"").is_err(), "{field}");
    }
    for path in [
        "../escape.js",
        "C:/escape.js",
        "node_modules/@fixture/../escape.js",
        "node_modules/@fixture/aux.js",
        "node_modules/@fixture",
        "NODE_MODULES/@fixture/adapter.js",
        "plain/@fixture/adapter.js",
        "node_modules/@fixture/adapter/evil.js:stream",
        "node_modules/@fixture/adapter/dist/ACP.mjs",
    ] {
        let mut contract = valid.clone();
        contract["files"][path] = serde_json::json!("a".repeat(64));
        assert!(reviewed_fixture(contract).validate(b"").is_err(), "{path}");
    }
}

#[test]
fn windows_acp_contract_rejects_empty_fake_and_wrong_arch_installations() {
    let staging = tempfile::tempdir().unwrap();
    let runtime = staging.path().join("runtime");
    let bytes = pe_fixture("aarch64");
    let artifact = fixture(&bytes);
    assert!(verify_native(&runtime, &artifact, "aarch64").is_err());
    std::fs::create_dir_all(runtime.join("bin")).unwrap();
    let entry = runtime.join("bin/fixture.exe");
    assert!(verify_native(&runtime, &artifact, "aarch64").is_err());
    std::fs::write(&entry, b"fake executable").unwrap();
    assert!(verify_native(&runtime, &artifact, "aarch64").is_err());
    std::fs::write(&entry, &bytes).unwrap();
    assert!(verify_native(&runtime, &artifact, "x86_64").is_err());
    assert_eq!(verify_native(&runtime, &artifact, "aarch64").unwrap().0, entry.to_str().unwrap());
    std::fs::write(runtime.join("bin/unreviewed.dll"), b"unreviewed DLL").unwrap();
    assert!(verify_native(&runtime, &artifact, "aarch64").is_err());
}

#[test]
fn windows_acp_contract_rejects_path_pollution_and_unpinned_patch() {
    let mut artifact = fixture(&[]);
    assert!(artifact.validate(b"").is_ok());
    assert!(artifact.validate(b"unreviewed patch").is_err());
    for path in [
        "../escape",
        "bin\\fixture.exe",
        "C:/fixture.exe",
        "bin/aux.dll",
        "bin/ok.exe:bad",
        "bin/x.",
    ] {
        artifact.contract.files.insert(path.into(), "a".repeat(64));
        assert!(artifact.validate(b"").is_err(), "{path}");
        artifact.contract.files.remove(path);
    }
    artifact.contract.files.insert("BIN/Fixture.exe".into(), "a".repeat(64));
    assert!(artifact.validate(b"").is_err());
}

#[test]
fn windows_acp_contract_rejects_other_command_or_arguments() {
    let staging = tempfile::tempdir().unwrap();
    let reviewed = staging.path().join("reviewed.exe");
    let other = staging.path().join("other.exe");
    std::fs::write(&reviewed, b"reviewed").unwrap();
    std::fs::copy(&reviewed, &other).unwrap();
    let installed = (reviewed.to_str().unwrap().to_owned(), vec!["--acp".into()]);
    assert!(
        verify_identity(installed.clone(), reviewed.to_str().unwrap(), Some(&installed.1)).is_ok()
    );
    assert!(
        verify_identity(installed.clone(), other.to_str().unwrap(), Some(&installed.1)).is_err()
    );
    assert!(verify_identity(installed, reviewed.to_str().unwrap(), Some(&[])).is_err());
}

#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn windows_acp_contract_checks_the_native_test_executable_architecture() {
    let executable = std::env::current_exe().unwrap();
    assert!(verify_pe(&executable, ARCH).is_ok());
    let foreign_arch = if ARCH == "x86_64" { "aarch64" } else { "x86_64" };
    assert!(verify_pe(&executable, foreign_arch).is_err());
}

#[test]
fn windows_deepagents_components_pin_both_node_architectures_without_model_advertising() {
    for arch in ["x86_64", "aarch64"] {
        let (target, (_, patch)) = select("deepagents", arch).unwrap();
        let Target::Reviewed { artifact } = target else { panic!("DeepAgents fixed installer missing") };
        artifact.validate(patch).unwrap();
        assert!(!artifact.cli_local && !artifact.session_model);
        assert_eq!(artifact.archive_components.len(), 56);
        assert_eq!(artifact.contract.files.len(), 4856);
        assert_eq!(artifact.script.as_deref(), Some("node_modules/deepagents-acp/dist/cli.js"));
        assert!(artifact.args.is_empty());
        assert!(artifact.contract.files.contains_key(&artifact.contract.bin));
        let expected = if arch == "x86_64" { "node-v22.22.3-win-x64/node.exe" } else { "node-v22.22.3-win-arm64/node.exe" };
        assert_eq!(artifact.contract.bin, expected);
        assert_eq!(artifact.original.len(), 1);
        assert!(artifact.contract.files.keys().all(|name| !name.ends_with(".py")));
    }
}

#[test]
fn windows_deepagents_pnpm_paths_keep_literal_version_names_within_the_pinned_tree() {
    assert!(node_artifact_path("node_modules/sdk/dist/node_modules/.pnpm/p-queue@9.1.0/node_modules/p-queue/index.js"));
    for path in [
        "node_modules/sdk@1/index.js", "node_modules/.pnpm/../outside.js",
        "node_modules/.pnpm/p@1/../../outside.js", "node_modules/.pnpm/p@1/CON.js",
    ] {
        assert!(!node_artifact_path(path), "{path}");
    }
}

#[test]
fn windows_contracts_embed_zstd_payloads_that_decompress_byte_for_byte_and_cache() {
    const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
    let windows_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/managed_runtime/windows");
    let mut total_raw = 0usize;
    let mut total_compressed = 0usize;

    for (index, &(key, compressed, _)) in WINDOWS_CONTRACTS.iter().enumerate() {
        assert!(
            compressed.starts_with(&ZSTD_MAGIC),
            "embedded contract {key} must be zstd-compressed"
        );
        let expected = std::fs::read(windows_dir.join(format!("{key}.json")))
            .unwrap_or_else(|err| panic!("read source contract {key}.json: {err}"));
        let first = decode_contract_json(index).expect("decompress embedded contract");
        let second = decode_contract_json(index).expect("reuse cached embedded contract");
        assert!(
            std::ptr::eq(first, second),
            "contract {key} decompression must be cached per agent"
        );
        assert_eq!(first, expected.as_slice(), "decompressed contract {key} differs from source");
        total_raw += expected.len();
        total_compressed += compressed.len();
    }

    assert!(
        total_compressed * 5 < total_raw,
        "zstd compression must cut embedded Windows contracts by >80% (raw={total_raw}, compressed={total_compressed})"
    );
}
