use vw_acp::built_in_agent_specs;

#[test]
fn acp_onboarding_mimo_code_registry_contract() {
    let specs = built_in_agent_specs();
    let spec = specs.get("mimo-code").expect("MiMo Code must be registered");
    assert_eq!(spec.display_name, "MiMo Code");
    assert_eq!(vw_acp::resolve_agent_spec("mimo-code"), Some(spec.clone()));
    assert!(spec.env.is_empty());
    if spec.command.is_empty() {
        assert!(cfg!(windows) || cfg!(target_os = "linux"));
        assert!(spec.args.is_empty());
    } else if spec.command == "npx" {
        assert!(!cfg!(windows));
        assert_eq!(spec.args, ["-y", "@mimo-ai/cli@0.1.17", "acp"]);
    } else {
        assert_eq!(std::path::Path::new(&spec.command).file_stem().unwrap(), "mimo");
        if cfg!(windows) {
            assert!(std::path::Path::new(&spec.command).is_absolute());
            assert_eq!(spec.args, ["acp", "--pure"]);
        } else {
            assert_eq!(spec.args, ["acp"]);
        }
    }
}

#[cfg(windows)]
#[test]
fn windows_mimo_code_installer_does_not_enable_either_model_source() {
    assert!(acp_agent_registry::builtin_agent_install_supported("mimo-code"));
    assert_eq!(acp_agent_registry::windows_acp_model_sources("mimo-code"), (false, false));
    let spec = vw_acp::resolve_agent_spec("mimo-code").unwrap();
    for session_model in [false, true] {
        let error = acp_agent_registry::verify_windows_acp_launch(
            "mimo-code", &spec.command, &spec.args, session_model,
        ).unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
}

#[cfg(windows)]
#[test]
fn windows_mimo_code_native_access_rechecks_the_current_grant() {
    for granted in [false, true, false] {
        let result = vw_acp::AcpClient::ensure_desktop_native_access("mimo-code", granted);
        if granted {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(vw_acp::AcpError::Initialize(ref message))
                if message == "mimo-code on Windows requires a current full access grant for native tools"));
        }
    }
}

#[cfg(windows)]
#[tokio::test]
async fn windows_mimo_code_rejects_both_sources_before_executing_an_override() {
    for managed in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let command = root.path().join("mimo.cmd");
        let marker = root.path().join("executed.txt");
        std::fs::write(&command, "@echo off\r\necho executed>\"%~dp0executed.txt\"\r\n").unwrap();
        let mut env = std::collections::HashMap::new();
        if managed {
            env.insert("VW_ACP_LAUNCH_REFERENCE".into(), "fixture-mimo-reference".into());
        }
        let client = vw_acp::AcpClient::new(
            "mimo-code",
            vw_acp::AcpAgentConfig {
                command: command.display().to_string(),
                args: vec!["acp".into(), "--pure".into()],
                env,
            },
        );
        // No desktop context: the production artifact gate must still apply.
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            client.create_session(root.path()),
        ).await.expect("MiMo launch rejection deadline");
        assert!(matches!(result, Err(vw_acp::AcpError::Initialize(ref message))
            if message == "Windows ACP has no reviewed launch for the selected model source"));
        assert!(!client.has_active_prompt());
        client.close().await.unwrap();
        assert!(!marker.exists(), "rejected MiMo override must never execute");
    }
}

// This peer stands in for MiMo on hosts that permit explicit fixture commands
// under a built-in key. Windows requires the reviewed PE for that key.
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
 elif m=='session/new':result={'sessionId':'mimo_code-fixture'}
 elif m=='session/prompt':
  if r['params']['prompt'][0]['text']=='cancel':
   cancel=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(cancel)+'\n')
   assert cancel['method']=='session/cancel',cancel
   print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'stopReason':'cancelled'}}),flush=True)
   continue
  if sys.argv[2]=='deny':
   print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'mimo_code-fixture','path':sys.argv[1]+'.denied','content':'denied'}}),flush=True)
   response=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(response)+'\n')
   assert 'error' in response,response
  result={'stopReason':'end_turn'}
 else:result={}
 if 'id' in r:print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}),flush=True)
"#).unwrap();
    let client = AcpClient::new(
        "mimo-code",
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
async fn acp_onboarding_mimo_code_session_lifecycle() {
    run_peer(false).await;
}

#[cfg(not(windows))]
#[tokio::test]
async fn acp_onboarding_mimo_code_permission_denial() {
    run_peer(true).await;
}

