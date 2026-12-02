use vw_acp::built_in_agent_specs;

#[test]
fn acp_onboarding_dimcode_registry_contract() {
    let specs = built_in_agent_specs();
    let spec = specs.get("dimcode").expect("DimCode must be registered");
    assert_eq!(spec.display_name, "DimCode");
    #[cfg(windows)]
    {
        assert!(spec.command.is_empty());
        assert!(spec.args.is_empty());
    }
    #[cfg(not(windows))]
    if spec.command == "npx" {
        assert_eq!(spec.args, ["-y", "dimcode@0.5.28", "acp"]);
    } else {
        assert_eq!(std::path::Path::new(&spec.command).file_stem().unwrap(), "dim");
        assert_eq!(spec.args, ["acp"]);
    }
}

#[cfg(unix)]
async fn run_peer(deny: bool, stdio: bool) {
    use vw_acp::{AcpAgentConfig, AcpClient, PromptRequest, SessionStrategy};
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("peer.py");
    let capture = directory.path().join("frames.jsonl");
    std::fs::write(&script, r#"
import json,sys
permission_options=[{
 'id':'permission', 'name':'Permission', 'type':'select', 'currentValue':'read-only',
 'options':[{'value':value,'name':value} for value in ('read-only','workspace-write','full-access')]
}]
permission_confirmed=False
for line in sys.stdin:
 r=json.loads(line)
 with open(sys.argv[1],'a') as f:f.write(line)
 if 'method' not in r:continue
 m=r['method']
 if m=='initialize':result={'protocolVersion':1,'agentCapabilities':{},'authMethods':[]}
 elif m=='session/new':result={'sessionId':'dimcode-fixture','configOptions':permission_options}
 elif m=='session/set_config_option':
  assert r['params']=={'sessionId':'dimcode-fixture','configId':'permission','value':'read-only'},r
  permission_confirmed=True
  result={'configOptions':permission_options}
 elif m=='session/prompt':
  assert permission_confirmed,r
  if r['params']['prompt'][0]['text']=='cancel':
   cancel=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(cancel)+'\n')
   assert cancel['method']=='session/cancel',cancel
   print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'stopReason':'cancelled'}}),flush=True)
   continue
  if sys.argv[2]=='deny':
   print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'dimcode-fixture','path':sys.argv[1]+'.denied','content':'denied'}}),flush=True)
   response=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(response)+'\n')
   assert 'error' in response,response
  result={'stopReason':'end_turn'}
 else:result={}
 if 'id' in r:print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}),flush=True)
"#).unwrap();
    let client = AcpClient::new(
        "dimcode",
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
    .with_permission_mode(vw_acp::PermissionMode::DenyAll)
    .with_mcp_servers(if stdio {
        vec![
            serde_json::from_value(serde_json::json!({
                "name":"selected", "command":"unstarted-mcp", "args":[], "env":[]
            }))
            .unwrap(),
        ]
    } else {
        Vec::new()
    });
    if stdio {
        let error = client.create_session(directory.path()).await.unwrap_err();
        assert!(error.to_string().contains("DimCode does not support ACP stdio MCP"), "{error}");
        client.close().await.unwrap();
        return;
    }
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

#[cfg(unix)]
#[tokio::test]
async fn acp_onboarding_dimcode_session_lifecycle() {
    run_peer(false, false).await;
}

#[cfg(unix)]
#[tokio::test]
async fn acp_onboarding_dimcode_permission_denial() {
    run_peer(true, false).await;
}

#[cfg(unix)]
#[tokio::test]
async fn acp_onboarding_dimcode_rejects_stdio_mcp_instead_of_silently_ignoring_it() {
    run_peer(false, true).await;
}
