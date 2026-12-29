use super::*;
use serde_json::json;

fn options() -> Value {
    gateway_session::stream::merge_gateway_request_options(
        Some(json!({"acp_model_source":"session_model"})),
        Some("east".into()),
        Some(vec![]),
        None,
        None,
        Some("nova".into()),
        None,
        None,
    )
}

#[test]
fn collab_25_rejects_before_launch_and_checks_terminal_evidence() {
    for patch in [
        json!({"acp_agent":"employee-acp"}),
        json!({"acp_agent":"native_cli"}),
        json!({"acp_model_source":"cli_local"}),
        json!({"acp_history_strategy":"full"}),
        json!({"acp_native_selection":null}),
        json!({"acp_agent":"p/m"}),
    ] {
        let mut input = options();
        input.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        assert!(bind(&mut input).is_err());
    }
    assert_eq!(terminal(None), Err(Error::MissingEvidence));
    assert_eq!(terminal(Some("length")), Err(Error::MissingEvidence));
    assert_eq!(terminal(Some("session_changed")), Err(Error::OwnershipLost));
    assert_eq!(terminal(Some("cancelled")), Err(Error::Cancelled));
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn collab_25_owner_handshake_and_denied_write_override_end_turn() {
    controlled_steps(&[
        ("review", Ok(())),
        ("lost", Err(Error::OwnershipLost)),
        ("write", Err(Error::Denied)),
        ("cancel", Err(Error::Cancelled)),
    ])
    .await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn collab_39_acp_review_and_denied_write_with_success_claim() {
    controlled_steps(&[("review jade-39", Ok(())), ("implement jade-39", Err(Error::Denied))])
        .await;
}

#[cfg(unix)]
async fn controlled_steps(cases: &[(&str, Result<(), Error>)]) {
    use acp_types::{AcpAgentConfig, PromptRequest};
    let peer = r#"
import json, sys
def send(**fields):
    print(json.dumps(dict(jsonrpc='2.0', **fields)),flush=True)
for line in sys.stdin:
    r=json.loads(line)
    method=r.get('method')
    if method=='initialize':
        assert r['params']['clientCapabilities']['_meta']['compass.owner-approval.v1']
        send(id=r['id'],result={'protocolVersion':1,'agentCapabilities':{'_meta':{'compass.owner-approval.v1':True}},'_meta':{'ownerApprovalRequired':True}})
    elif method=='session/new':
        assert r['params']['_meta']['compass.peers-disabled']
        assert not r['params']['mcpServers']
        send(id=r['id'],result={'sessionId':'child','_meta':{'ownerApprovalRequired':True}})
    elif method=='session/prompt':
        assert r['params']['sessionId']=='child'
        prompt=r['params']['prompt'][0]['text']
        if prompt in ('write','implement jade-39'):
            send(id=91,method='session/request_permission',params={'sessionId':'child','toolCall':{'toolCallId':'op','title':'Write','kind':'edit'},'options':[{'optionId':'yes','kind':'allow_once','name':'Allow'},{'optionId':'no','kind':'reject_once','name':'Reject'}]})
            assert json.loads(next(sys.stdin))['result']['outcome']['optionId']=='no'
        session='other' if r['params']['prompt'][0]['text']=='lost' else 'child'
        report={'review jade-39':'PASSED\nreview-ok-39','implement jade-39':'delivery recorded 39'}.get(prompt,'report')
        send(method='session/update',params={'sessionId':session,'update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':report}}})
        if r['params']['prompt'][0]['text']=='cancel':
            assert json.loads(next(sys.stdin))['method']=='session/cancel'
        send(id=r['id'],result={'stopReason':'end_turn'})
"#;
    for &(prompt, expected) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut input = options();
        assert_eq!(bind(&mut input), Ok(AcpModelSource::SessionModel));
        assert_eq!(input["acp_history_strategy"], "discard");
        assert_eq!(input["full_access"], false);
        let parsed =
            llm_runtime::acp::config::parse_acp_options::<()>(&input, "nova", &Default::default())
                .unwrap();
        let client = acp_client::AcpClient::new(
            input["acp_agent"].as_str().unwrap(),
            AcpAgentConfig {
                command: "python3".into(),
                args: vec!["-I".into(), "-c".into(), peer.into()],
                ..Default::default()
            },
        )
        .with_permission_mode(parsed.permission_mode.unwrap())
        .with_non_interactive_permissions(parsed.non_interactive_permissions);
        let result = tokio::time::timeout(std::time::Duration::from_secs(15), async {
            let ready = tokio::sync::Notify::new();
            let mut observe = |event| {
                if matches!(event, acp_types::PromptEvent::TextDelta(_)) {
                    ready.notify_one();
                }
            };
            let request =
                client.run_prompt(PromptRequest::new(dir.path().to_owned(), prompt), &mut observe);
            let cancel = async {
                if prompt == "cancel" {
                    ready.notified().await;
                    assert!(client.cancel("child").await.unwrap());
                }
            };
            tokio::join!(request, cancel).0
        })
        .await
        .unwrap()
        .unwrap();
        client.close().await.unwrap();
        assert_eq!(
            result.deltas.concat(),
            match prompt {
                "lost" => "",
                "review jade-39" => "PASSED\nreview-ok-39",
                "implement jade-39" => "delivery recorded 39",
                _ => "report",
            }
        );
        assert_eq!(result.session_id, "child");
        assert_eq!(terminal(result.finish_reason.as_deref()), expected);
        assert_eq!(
            client.permission_stats().denied,
            i64::from(matches!(prompt, "write" | "implement jade-39"))
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
