use super::*;

fn selection() -> AcpNativeSelection {
    AcpNativeSelection {
        backend: "fixture".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Config("engine".into()),
            value: AcpNativeValue::Select("b".into()),
        }],
    }
}

fn options() -> Vec<agent_client_protocol::SessionConfigOption> {
    serde_json::from_value(serde_json::json!([{
        "id":"engine","name":"Engine","type":"select","category":"model",
        "currentValue":"a","options":[{"value":"a","name":"A"},{"value":"b","name":"B"}]
    }]))
    .unwrap()
}

#[test]
fn acp_native_11_no_session_query_and_unavailable_preview() {
    let mut preview = Preview::new("fixture", NativeAccess::Custom, None);
    let response = preview.stateless(options(), true).unwrap();
    assert!(matches!(response, AcpNativeResponse::Catalog(_)));
    assert_eq!(preview.stateless(vec![], true), Some(AcpNativeResponse::NoCapability));
    let mut change = Preview::new("fixture", NativeAccess::Custom, Some(selection()));
    assert_eq!(change.stateless(options(), true), None);
    let AcpNativeResponse::Catalog(catalog) = preview.stateless(options(), false).unwrap() else {
        panic!()
    };
    assert_eq!(catalog.options[0].read_only, Some(AcpNativeReadOnly::ConnectionRequired));
}

#[cfg(unix)]
fn fixture(root: &Path, account: &str) -> AcpClient {
    let script = r#"import json,os,sys,time
model = dict(id="engine",name="Engine",category="model",type="select",currentValue="a",
             options=[dict(value=v,name=v) for v in ["a","b"]])
def options():
    level = "high" if model["currentValue"] == "b" else "low"
    return [model,dict(id="level",name=sys.argv[2],category="thought_level",type="select",
        currentValue=level,options=[dict(value=level,name=level)])]
for line in sys.stdin:
    req=json.loads(line)
    m=req["method"]
    p=req["params"]
    with open(sys.argv[1],"a") as f: print(m,os.getpid(),p.get("cwd",""),file=f)
    if m=="initialize":
        if sys.argv[2]!="chat":
            assert not p["clientCapabilities"].get("terminal")
            assert not p["clientCapabilities"].get("fs",{}).get("writeTextFile")
        result=dict(protocolVersion=p["protocolVersion"],agentCapabilities={})
    elif m=="session/new":
        if sys.argv[2]=="disconnect": sys.exit(1)
        if sys.argv[2] in ["login","reject"]:
            code=-32000 if sys.argv[2]=="login" else -32602
            print(json.dumps(dict(jsonrpc="2.0",id=req["id"],error=dict(code=code,message="private"))),flush=True)
            continue
        if sys.argv[2]=="stall": time.sleep(60)
        result=dict(sessionId="same",configOptions=options())
    elif m=="session/set_config_option":
        assert p["configId"]=="engine"
        model["currentValue"]=p["value"]
        result=dict(configOptions=options())
    else: raise Exception(m)
    print(json.dumps(dict(jsonrpc="2.0",id=req["id"],result=result)),flush=True)
"#;
    AcpClient::new(
        "fixture",
        acp_types::AcpAgentConfig {
            command: "python3".into(),
            args: vec![
                "-c".into(),
                script.into(),
                root.join(account).display().to_string(),
                account.into(),
            ],
            env: Default::default(),
        },
    )
}

#[cfg(unix)]
#[tokio::test]
async fn acp_native_11_fresh_drafts_replace_levels_and_leave_active_session_alone() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let active = fixture(dir.path(), "chat");
    active.create_session(dir.path()).await.unwrap();
    let before = active.session_capabilities("same").unwrap().config_options;
    for (root, account, intent, level) in
        [(dir.path(), "one", Some(selection()), "high"), (other.path(), "two", None, "low")]
    {
        let client = fixture(root, account);
        assert!(!root.join(account).exists());
        let preview = Preview::new("fixture", NativeAccess::Custom, intent);
        let response = probe(client, root, preview, DraftAccess::Preview).await;
        let AcpNativeResponse::Catalog(catalog) = response else { panic!("{response:?}") };
        assert_eq!(catalog.options[1].name, account);
        assert_eq!(catalog.options[1].current, Some(AcpNativeValue::Select(level.into())));
        let log = std::fs::read_to_string(root.join(account)).unwrap();
        let methods: Vec<_> =
            log.lines().map(|line| line.split_whitespace().next().unwrap()).collect();
        let mut expected = vec!["initialize", "session/new"];
        if account == "one" {
            expected.push("session/set_config_option");
        }
        assert_eq!(methods, expected);
        assert!(log.contains(root.to_str().unwrap()));
    }
    assert_eq!(active.session_capabilities("same").unwrap().config_options, before);
    active.close().await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn acp_native_11_cancel_stalled_session_reaps_child() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let log = root.join("stall");
    let task = tokio::spawn(async move {
        probe(
            fixture(&root, "stall"),
            &root,
            Preview::new("fixture", NativeAccess::Custom, None),
            DraftAccess::Preview,
        )
        .await
    });
    tokio::time::timeout(Duration::from_secs(10), async {
        let pid = loop {
            if let Ok(text) = std::fs::read_to_string(&log)
                && let Some(line) = text.lines().find(|s| s.starts_with("session/new "))
            {
                break line.split_whitespace().nth(1).unwrap().to_owned();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        while std::process::Command::new("kill")
            .args(["-0", &pid])
            .output()
            .unwrap()
            .status
            .success()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn acp_native_11_no_launch_without_grant_and_typed_remote_errors() {
    let root = tempfile::tempdir().unwrap();
    for (name, access, error) in [
        ("blocked", DraftAccess::StatelessOnly, Failure::ConnectionRequired),
        ("disconnect", DraftAccess::Preview, Failure::ConnectionRequired),
        ("login", DraftAccess::Inspect, Failure::LoginRequired),
        ("reject", DraftAccess::Inspect, Failure::Rejected),
    ] {
        let response = probe(
            fixture(root.path(), name),
            root.path(),
            Preview::new("fixture", NativeAccess::Custom, None),
            access,
        )
        .await;
        assert_eq!(response, Response::Failed(error));
        let log = root.path().join(name);
        if name == "blocked" {
            assert!(!log.exists());
        } else {
            assert_eq!(std::fs::read_to_string(log).unwrap().lines().count(), 2);
        }
    }
}

#[test]
fn acp_native_11_legacy_never_sets_model_or_invents_readback() {
    let info=SessionCapabilities {
        session_id:"s".into(),modes:None,config_options:None,
        models:Some(serde_json::from_value(serde_json::json!({
            "currentModelId":"a","availableModels":[{"modelId":"a","name":"A"},{"modelId":"b","name":"B"}]
        })).unwrap()),
    };
    let mut preview = Preview::new("fixture", NativeAccess::Custom, None);
    let ControlFlow::Break(Response::Catalog(catalog)) = preview.step(&info, true).unwrap() else {
        panic!()
    };
    assert_eq!(catalog.options[0].read_only, Some(AcpNativeReadOnly::ConnectionRequired));
    assert!(
        matches!(&catalog.options[0].kind,AcpNativeKind::Select(items) if items.len()==1 && items[0].id=="a")
    );
    let mut selection = selection();
    selection.values[0].address = AcpNativeAddress::Model;
    let mut preview = Preview::new("fixture", NativeAccess::Custom, Some(selection));
    assert!(matches!(preview.step(&info, true), Err(Failure::PreviewUnavailable)));
}

#[cfg(unix)]
#[tokio::test]
async fn acp_native_11_stateless_catalog_skips_process_and_session() {
    let root = tempfile::tempdir().unwrap();
    let client = fixture(root.path(), "stateless");
    let preview = Preview::new("fixture", NativeAccess::Custom, None);
    let response =
        probe_with_options(client, root.path(), preview, DraftAccess::Preview, Some(options()))
            .await;
    assert!(matches!(response, Response::Catalog(_)));
    assert!(!root.path().join("stateless").exists());
}
