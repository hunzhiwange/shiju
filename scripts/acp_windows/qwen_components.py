"""Qwen ARM64 feeds fixed upstream archives into the production Windows stage."""



def production_contract(target, check):
    check(target["status"] == "reviewed" and target["archive_format"] == "zip"
          and target["layout"] == "standalone" and target["version"] == "0.26.7"
          and target["bin"] == "node-v22.23.4-win-arm64/node.exe"
          and target["script"] == "qwen-code/lib/cli-entry.js"
          and target["args"] == ["--acp", "--experimental-skills"]
          and target["archive_url"] == target["candidate"]["node_zip"]["url"]
          and target["archive_sha256"] == target["candidate"]["node_zip"]["sha256"]
          and target["archive_size"] == target["candidate"]["node_zip"]["size"]
          and target["cli_local"] is True and target["session_model"] is False
          and len(target.get("original", {})) == 5 and bool(target.get("patch_sha256")),
          "qwen_arm64_component_contract_mismatch")
    check(target["files"][target["bin"]]
          == target["candidate"]["node"]["members"]["package/bin/node.exe"]
          and target["original"][target["script"]]
          == target["candidate"]["npm"]["members"]["package/cli-entry.js"]
          and target["files"][target["script"]]
          == target["candidate"]["patch"]["reference_outputs"]["cli-entry.js"],
          "qwen_arm64_component_identity_mismatch")
    outputs = set()
    for component in target["archive_components"]:
        for path in component["members"].values():
            check(path not in outputs and path in target["files"], "qwen_arm64_component_overlap")
            outputs.add(path)
    check(set(target["files"]) - outputs == {
        target["bin"], "node-v22.23.4-win-arm64/LICENSE",
    }, "qwen_arm64_component_closure_mismatch")
    check(target["files"]["qwen-code/lib/vendor/ripgrep/arm64-win32/rg.exe"]
          == target["candidate"]["ripgrep"]["members"]["package/bin/rg.exe"],
          "qwen_arm64_ripgrep_provenance_mismatch")
