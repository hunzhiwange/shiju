use super::*;

fn owned() -> Control {
    let mut control = Control::default();
    let new = json!({"id":1,"method":"session/new","params":{"cwd":"/host/work","mcpServers":[]}});
    let Route::Native(new) = control.host(new) else { panic!("new session rejected") };
    assert_eq!(new["params"]["cwd"], "/tmp/work");
    assert_eq!(new["params"]["environmentPolicy"]["grants"][0]["expose_to"], "in_process");
    control.native(json!({"id":1,"result":{"sessionId":"owned"}}), Path::new("/host/work"));
    control.host(json!({"id":2,"method":"session/prompt","params":{"sessionId":"owned"}}));
    control
}

fn read(sid: &str, path: &str) -> Value {
    json!({"id":"native-read","method":"builtin_call","params":{
        "sessionId":sid,"name":"read_file","args":[{"path":path}]}})
}

#[test]
fn harn_control_preserves_read_id_and_returns_content_to_native() {
    let mut control = owned();
    let Route::Host(request) =
        control.native(read("owned", "/tmp/work/file.txt"), Path::new("/host/work"))
    else {
        panic!("scoped read not forwarded")
    };
    assert_eq!(request["method"], "fs/read_text_file");
    assert_eq!(request["id"], "native-read");
    assert_eq!(request["params"]["path"], "/host/work/file.txt");
    let Route::Native(response) =
        control.host(json!({"id":"native-read","result":{"content":"fixture"}}))
    else {
        panic!("read result not returned")
    };
    assert_eq!(response["result"], "fixture");
    assert_eq!(response["id"], "native-read");
}

#[test]
fn harn_control_rejects_cross_session_reads_escapes_and_writes() {
    let mut control = owned();
    let mut write = read("owned", "file.txt");
    write["params"]["name"] = json!("write_file");
    for request in [
        read("other", "file.txt"),
        read("owned", "../secret"),
        read("owned", "/etc/passwd"),
        read("owned", "/tmp/work/../secret"),
        write,
    ] {
        let Route::Native(response) = control.native(request, Path::new("/host/work")) else {
            panic!("unscoped effect reached host")
        };
        assert!(response.get("error").is_some());
    }
}

#[test]
fn harn_control_cancellation_revokes_callbacks_until_prompt_finishes() {
    let mut control = owned();
    control.host(json!({"method":"session/cancel","params":{"sessionId":"owned"}}));
    let Route::Native(response) =
        control.native(read("owned", "file.txt"), Path::new("/host/work"))
    else {
        panic!("cancelled read reached host")
    };
    assert!(response.get("error").is_some());
    assert!(matches!(
        control.host(json!({"id":3,"method":"session/prompt","params":{"sessionId":"owned"}})),
        Route::Host(_)
    ));
    control.native(json!({"id":2,"result":{}}), Path::new("/host/work"));
    assert!(matches!(
        control.host(json!({"id":4,"method":"session/prompt","params":{"sessionId":"owned"}})),
        Route::Native(_)
    ));
}

#[test]
fn harn_control_refuses_host_environment_override_and_mcp_before_native() {
    for params in [json!({"environmentPolicy":{}}), json!({"mcpServers":[{"name":"external"}]})] {
        let mut control = Control::default();
        assert!(matches!(
            control.host(json!({"id":1,"method":"session/new","params":params})),
            Route::Host(_)
        ));
    }
}

#[test]
fn harn_control_blocks_native_rpc_bypasses_and_foreign_notifications() {
    let mut control = owned();
    for method in
        ["fs/write_text_file", "fs/read_text_file", "terminal/create", "session/request_permission"]
    {
        let request = json!({"id":99,"method":method,"params":{"sessionId":"owned"}});
        let Route::Native(response) = control.native(request, Path::new("/host/work")) else {
            panic!("direct native host method escaped the read-only gate")
        };
        assert!(response.get("error").is_some());
    }
    let notification = |sid| json!({"method":"session/update","params":{"sessionId":sid}});
    assert!(matches!(
        control.native(notification("other"), Path::new("/host/work")),
        Route::Discard
    ));
    assert!(matches!(
        control.native(notification("owned"), Path::new("/host/work")),
        Route::Host(_)
    ));
}

#[tokio::test]
async fn harn_control_retains_partial_frame_when_read_future_is_cancelled() {
    use tokio::io::{AsyncWriteExt, BufReader};
    let (mut writer, reader) = tokio::io::duplex(1024);
    let mut reader = BufReader::new(reader);
    let mut pending = Vec::new();
    writer.write_all(b"{\"id\":").await.unwrap();
    assert!(
        tokio::time::timeout(
            std::time::Duration::from_millis(10),
            read_frame(&mut reader, &mut pending)
        )
        .await
        .is_err()
    );
    writer.write_all(b"1,\"result\":{}}\n").await.unwrap();
    assert_eq!(read_frame(&mut reader, &mut pending).await.unwrap().unwrap()["id"], 1);
    assert!(pending.is_empty());
}

#[test]
fn harn_control_does_not_advertise_unimplemented_restore_or_mcp() {
    let mut control = Control::default();
    let response = json!({"id":1,"result":{"agentCapabilities":{
        "loadSession":true,"mcpCapabilities":{"http":true},
        "sessionCapabilities":{"resume":{},"fork":{}}
    }}});
    let Route::Host(response) = control.native(response, Path::new("/host/work")) else {
        panic!("initialize response missing")
    };
    let capabilities = &response["result"]["agentCapabilities"];
    assert_eq!(capabilities["loadSession"], false);
    assert_eq!(capabilities["mcpCapabilities"], json!({}));
    assert!(capabilities["sessionCapabilities"].get("resume").is_none());
    assert!(capabilities["sessionCapabilities"].get("fork").is_none());
}
