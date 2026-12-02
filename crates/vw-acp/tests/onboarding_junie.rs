#[cfg(not(windows))]
#[test]
fn acp_onboarding_junie_registry_contract() {
    let specs = vw_acp::built_in_agent_specs();
    let spec = specs.get("junie").expect("Junie must be registered");
    assert_eq!(spec.display_name, "Junie");
    assert_eq!(
        std::path::Path::new(&spec.command).file_stem().unwrap().to_str().unwrap(),
        "junie"
    );
    assert_eq!(vw_acp::resolve_agent_spec("junie"), Some(spec.clone()));
    assert!(spec.env.is_empty());
    assert_eq!(spec.args, ["--acp=true"]);
}

#[test]
fn windows_junie_pins_both_native_installations_and_keeps_model_sources_disabled() {
    let contract: serde_json::Value = serde_json::from_str(include_str!(
        "../../libs/acp-agent-registry/src/managed_runtime/windows/junie.json"
    ))
    .unwrap();
    assert_eq!(contract["key"], "junie");
    for (arch, upstream, count) in [("x86_64", "amd64", 171), ("aarch64", "aarch64", 128)] {
        let target = &contract[arch];
        assert_eq!(target["status"], "reviewed");
        assert_eq!(target["args"], serde_json::json!(["--acp=true"]));
        assert_eq!(target["archive_url"], format!(
            "https://github.com/JetBrains/junie/releases/download/4100.5/junie-release-4100.5-windows-{upstream}.zip"
        ));
        let files = target["files"].as_object().unwrap();
        assert_eq!(files.len(), count);
        assert_eq!(target["bin"], "junie/junie.exe");
        assert_eq!(target["engine"], "junie/runtime/bin/java.exe");
        for file in [
            "junie/junie.exe",
            "junie/runtime/bin/java.exe",
            "junie/runtime/bin/jli.dll",
            "junie/runtime/bin/server/jvm.dll",
            "junie/app/junie.cfg",
            &format!("junie/app/junie-release-4100.5-windows-{upstream}.jar"),
        ] {
            assert!(files.contains_key(file), "Missing pinned dependency {file}");
        }
        assert_eq!(target["cli_local"], false);
        assert_eq!(target["session_model"], false);
    }
}

#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn windows_junie_advertises_install_but_rejects_model_launches() {
    use acp_agent_registry::{
        builtin_agent_install_supported, manual_install_commands, verify_windows_acp_launch,
        windows_acp_model_sources,
    };

    let specs = vw_acp::built_in_agent_specs();
    let spec = specs.get("junie").expect("Junie must be registered");
    assert_eq!(spec.display_name, "Junie");
    assert!(builtin_agent_install_supported("junie"));
    assert!(manual_install_commands("junie").is_empty());
    assert_eq!(windows_acp_model_sources("junie"), (false, false));
    for session_model in [false, true] {
        let error = verify_windows_acp_launch(
            "junie",
            r"C:\fixture\junie.exe",
            &["--acp=true".into()],
            session_model,
        )
        .unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
}

#[cfg(not(windows))]
async fn run_peer(deny: bool) {
    use vw_acp::{AcpAgentConfig, AcpClient, PromptRequest, SessionStrategy};
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("peer.py");
    let capture = directory.path().join("frames.jsonl");
    std::fs::write(&script, r#"
import json,sys
for line in sys.stdin:
 r=json.loads(line)
 with open(sys.argv[1],'a') as f:f.write(line)
 if 'method' not in r:continue
 m=r['method']
 if m=='initialize':result={'protocolVersion':1,'agentCapabilities':{},'authMethods':[]}
 elif m=='session/new':result={'sessionId':'junie-fixture'}
 elif m=='session/prompt':
  if r['params']['prompt'][0]['text']=='cancel':
   cancel=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(cancel)+'\n')
   assert cancel['method']=='session/cancel',cancel
   print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'stopReason':'cancelled'}}),flush=True)
   continue
  if sys.argv[2]=='deny':
   print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'junie-fixture','path':sys.argv[1]+'.denied','content':'denied'}}),flush=True)
   response=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(response)+'\n')
   assert 'error' in response,response
  result={'stopReason':'end_turn'}
 else:result={}
 if 'id' in r:print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}),flush=True)
"#).unwrap();
    let client = AcpClient::new(
        "junie",
        AcpAgentConfig {
            command: "python3".into(),
            args: vec![
                "-u".into(),
                script.display().to_string(),
                capture.display().to_string(),
                if deny { "deny" } else { "allow" }.into(),
            ],
            env: Default::default(),
        },
    )
    .with_permission_mode(vw_acp::PermissionMode::DenyAll);
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        let session = client.create_session(directory.path()).await.unwrap();
        for _ in 0..2 {
            let response = client
                .run_prompt(
                    PromptRequest::new(directory.path().to_path_buf(), "fixture")
                        .with_session_strategy(SessionStrategy::ResumeOrLoad(
                            session.session_id.clone(),
                        )),
                    &mut |_| {},
                )
                .await
                .unwrap();
            assert_eq!(response.session_id, session.session_id);
        }
        if !deny {
            let request = PromptRequest::new(directory.path().to_path_buf(), "cancel")
                .with_session_strategy(SessionStrategy::ResumeOrLoad(session.session_id.clone()));
            let mut callback = |_| {};
            let prompt = client.run_prompt(request, &mut callback);
            let cancel = async {
                while !client.has_active_prompt() {
                    tokio::task::yield_now().await;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                assert!(client.cancel(&session.session_id).await.unwrap());
            };
            let (outcome, ()) = tokio::join!(prompt, cancel);
            outcome.unwrap();
            client
                .run_prompt(
                    PromptRequest::new(directory.path().to_path_buf(), "after cancel")
                        .with_session_strategy(SessionStrategy::ResumeOrLoad(
                            session.session_id.clone(),
                        )),
                    &mut |_| {},
                )
                .await
                .unwrap();
        }
    })
    .await
    .unwrap();
    client.close().await.unwrap();
    let frames: Vec<serde_json::Value> = std::fs::read_to_string(&capture)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(frames.iter().filter(|r| r["method"] == "initialize").count(), 1);
    assert_eq!(frames.iter().filter(|r| r["method"] == "session/new").count(), 1);
    assert_eq!(
        frames.iter().filter(|r| r["method"] == "session/prompt").count(),
        if deny { 2 } else { 4 }
    );
    if !deny {
        assert!(frames.iter().any(|r| r["method"] == "session/cancel"));
    }
    if deny {
        assert_eq!(frames.iter().filter(|r| r["id"] == 900 && r.get("error").is_some()).count(), 2);
        assert!(!capture.with_extension("jsonl.denied").exists());
    }
}

#[cfg(not(windows))]
#[tokio::test]
async fn acp_onboarding_junie_session_lifecycle() {
    run_peer(false).await;
}

#[cfg(not(windows))]
#[tokio::test]
async fn acp_onboarding_junie_permission_denial() {
    run_peer(true).await;
}
