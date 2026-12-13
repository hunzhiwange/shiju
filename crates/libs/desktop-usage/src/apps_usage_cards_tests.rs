use gateway_endpoint::{GatewayAuth, GatewayEndpoint};
use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

const SNAPSHOT: &str = r#"{
    "capabilities":["official_subscription"],
    "snapshot":{"result":{
        "source":{"kind":"official","id":"codex"},
        "credentialState":"valid",
        "outcome":{"status":"success","data":{"kind":"official_subscription","value":{
            "subscriptionType":"Pro","windows":[{"name":"5 小时","utilization":25}]
        }}}
    },"stale":false}
}"#;
const EMPTY: &str = r#"{"capabilities":["official_subscription"],"snapshot":null}"#;
const SELECTOR: &str = r#""appId":"codex","providerId":"provider-a","accountId":null,"kind":"official_subscription""#;

fn context() -> QueryContext {
    QueryContext {
        project: "project-a".into(),
        host: "local".into(),
        token: "fixture-token".into(),
    }
}

pub(super) fn gateway() -> (TcpListener, GatewayClient) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = GatewayEndpoint::new("127.0.0.1", listener.local_addr().unwrap().port())
        .with_auth(GatewayAuth { skey: Some("fixture-token".into()) });
    (listener, GatewayClient::new(endpoint).unwrap())
}

pub(super) fn request(
    listener: &TcpListener,
    expected: &str,
) -> (TcpStream, String, String) {
    let (mut stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        header.push(byte[0]);
    }
    let header = String::from_utf8(header).unwrap();
    assert!(header.starts_with(expected), "{header}");
    let lower = header.to_ascii_lowercase();
    assert!(lower.contains("authorization: bearer fixture-token\r\n"));
    let len = lower
        .lines()
        .find_map(|line| {
            line.strip_prefix("content-length:").map(|value| value.trim().parse().unwrap())
        })
        .unwrap_or(0);
    let mut body = vec![0; len];
    stream.read_exact(&mut body).unwrap();
    (stream, header, String::from_utf8(body).unwrap())
}

pub(super) fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
}

fn assert_snapshot_selection(header: &str) {
    for field in [
        "projectId=project-a",
        "targetHostId=local",
        "appId=codex",
        "providerId=provider-a",
        "kind=official_subscription",
    ] {
        assert!(header.contains(field), "missing {field}");
    }
}

#[tokio::test]
async fn usage_usage_cards_refreshes_empty_snapshot_after_gateway_completion() {
    let (listener, client) = gateway();
    let server = std::thread::spawn(move || {
        let (mut stream, _, _) = request(&listener, "GET /v1/apps/usage/snapshot?");
        respond(&mut stream, "200 OK", EMPTY);

        let (mut stream, _, _) = request(&listener, "GET /v1/apps/usage/snapshot?");
        respond(&mut stream, "200 OK", EMPTY);
        let (mut stream, _, body) = request(&listener, "POST /v1/apps/usage/refresh ");
        assert!(body.contains(SELECTOR));
        respond(&mut stream, "202 Accepted", r#"{"operationId":"op-1","status":"queued"}"#);
        let (mut stream, _, _) = request(&listener, "GET /v1/agent-apps/operations/op-1?");
        respond(
            &mut stream,
            "200 OK",
            r#"{"operationId":"op-1","status":"running","phase":"executing","projectId":"project-a","targetHostId":"local","correlationId":"op-1","cancelRequested":false,"items":[]}"#,
        );
        let (mut stream, _, _) = request(&listener, "GET /v1/agent-apps/operations/op-1/events?");
        respond(
            &mut stream,
            "200 OK",
            r#"{"operationId":"op-1","status":"completed","phase":"terminal","projectId":"project-a","targetHostId":"local","correlationId":"op-1","cancelRequested":false,"items":[{"appId":"codex","providerId":"provider-a","accountId":null,"kind":"official_subscription","status":"completed"}]}"#,
        );
        let (mut stream, header, _) = request(&listener, "GET /v1/apps/usage/snapshot?");
        assert_snapshot_selection(&header);
        respond(&mut stream, "200 OK", SNAPSHOT);
    });
    let context = context();
    let target = Target::Provider(AppId::Codex, "provider-a".into());
    let empty = read(&client, &context, &target, None).await.unwrap();
    assert_eq!(view::summary(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese), &empty[0].snapshot), ["暂无额度快照"]);
    let refreshed = read(&client, &context, &target, Some("provider-a")).await.unwrap();
    assert_eq!(refreshed[0].refresh_failure, None);
    assert_eq!(view::summary(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese), &refreshed[0].snapshot), ["官方额度", "Pro", "5 小时 · 剩余 75%"]);
    server.join().unwrap();
}

#[path = "apps_usage_cards/usage_events_25_tests.rs"]
mod usage_events_25_tests;
