use super::*;
#[test]
fn cc_apps_latest_version_selection_preserves_local_on_failure() {
    let result = select_latest(Some("1.2.3"), Err(UnknownReason::Network));
    assert_eq!(result.local_version.as_deref(), Some("1.2.3"));
    assert_eq!(result.unknown_reason, Some(UnknownReason::Network));
    assert!(!result.update_available);
}
#[test]
fn cc_apps_latest_version_selection_never_downgrades_or_replaces_dev() {
    for local in ["2.0.0", "0.1.0+238.gabcd", "1.0.0+dirty", "unknown"] {
        let result = select_latest(Some(local), Ok("1.2.3".into()));
        assert_eq!(result.local_version.as_deref(), Some(local));
        assert!(result.latest_version.is_none());
        assert!(!result.update_available);
        assert!(result.unknown_reason.is_some());
    }
}
#[test]
fn cc_apps_latest_version_selection_reports_real_updates() {
    let result = select_latest(Some("1.0.0"), Ok("1.2.3".into()));
    assert!(result.update_available);
    assert_eq!(result.latest_version.as_deref(), Some("1.2.3"));
    assert_eq!(
        select_latest(None, Ok("garbage".into())).unknown_reason,
        Some(UnknownReason::InvalidMetadata)
    );
}

#[test]
fn cc_apps_latest_version_selection_metadata_sources_and_preview_policy() {
    use serde_json::json;
    let tags = json!({"latest":"1.0.0","next":"2.0.0-beta.2","beta":"9.0.0"});
    assert_eq!(metadata_version(Source::Npm(true), &tags, Some("1.0.0")).unwrap(), "1.0.0");
    assert_eq!(
        metadata_version(Source::Npm(true), &tags, Some("2.0.0-beta.1")).unwrap(),
        "2.0.0-beta.2"
    );
    assert_eq!(metadata_version(Source::Npm(false), &tags, Some("2.0.0-beta.1")).unwrap(), "1.0.0");
    for next in ["invalid", "9.0.0+dirty", "0.1.0"] {
        assert_eq!(
            metadata_version(
                Source::Npm(true),
                &json!({"latest":"1.0.0","next":next}),
                Some("2.0.0")
            )
            .unwrap(),
            "1.0.0"
        );
    }
    assert_eq!(
        metadata_version(
            Source::Github,
            &json!({"name":"Hermes Agent v0.21.0 (v2026.8.31)", "tag_name":"v2026.8.31"}),
            None
        )
        .unwrap(),
        "v0.21.0"
    );
    for value in [
        json!({"tag_name":"v2026.8.31"}),
        json!({"tag_name":"v1.0.0", "prerelease":true}),
        json!({"message":"rate limited"}),
    ] {
        assert_eq!(
            metadata_version(Source::Github, &value, None),
            Err(UnknownReason::InvalidMetadata)
        );
    }
    assert_eq!(
        metadata_version(Source::Pypi, &json!({"info":{"version":"1.2.3"}}), None).unwrap(),
        "1.2.3"
    );
    assert_eq!(metadata_version(Source::Agy, &json!({"version":"1.2.3"}), None).unwrap(), "1.2.3");
    assert_eq!(agy_platform("windows", "x86_64").as_deref(), Some("windows_amd64"));
    assert_eq!(agy_platform("macos", "aarch64").as_deref(), Some("darwin_arm64"));
    assert_eq!(agy_platform("linux", "unsupported"), None);
}
#[tokio::test]
async fn cc_apps_latest_version_selection_http_failure_and_deadline() {
    use std::io::{Read, Write};
    use std::time::Duration;
    for (status, body, delay, expected) in [
        ("200 OK", r#"{"latest":"1.2.3"}"#, 0, Ok("1.2.3".to_owned())),
        ("503 Unavailable", "{}", 0, Err(UnknownReason::Network)),
        ("200 OK", "broken", 0, Err(UnknownReason::InvalidMetadata)),
        ("200 OK", "{}", 150, Err(UnknownReason::Network)),
    ] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut buffer = [0; 2048];
            let _ = stream.read(&mut buffer);
            std::thread::sleep(Duration::from_millis(delay));
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let result =
            fetch(&client, &url, Source::Npm(false), Some("1.0.0"), Duration::from_millis(80))
                .await;
        assert_eq!(result, expected);
        let selected = select_latest(Some("1.0.0"), result);
        assert_eq!(selected.local_version.as_deref(), Some("1.0.0"));
        server.join().unwrap();
    }
}

#[test]
fn cc_apps_native_cli_releases_fixed_sources_and_stable_versions() {
    use serde_json::json;
    use vw_api_app_identity::AppId::*;
    for (app, package) in
        [(Codex, "@openai/codex"), (Gemini, "@google/gemini-cli"), (OpenCode, "@opencode/cli")]
    {
        let source = native_cli_npm_source(app).unwrap();
        assert_eq!(source.package, package);
        let versions =
            ["0.80.0", "1.2.3", "2.9.1", "2.10.0", "v2.9.0", "2.10.0-rc.1", "2.10.3+test"];
        let metadata = json!({"name": package, "versions": versions.into_iter().map(|v|
            (v.to_owned(), json!({"name":package,"version":v}))).collect::<serde_json::Map<_,_>>()});
        let expected = if app == OpenCode {
            &["2.10.0", "2.9.1"][..]
        } else {
            &["2.10.0", "2.9.1", "1.2.3", "0.80.0"][..]
        };
        assert_eq!(npm_release_versions(source, &metadata).unwrap(), expected);
    }
    assert_eq!(catalog_npm_package(OpenCode), Some("opencode-ai"));
    assert!(native_cli_npm_source(ClaudeDesktop).is_none());
}

#[tokio::test]
async fn cc_apps_native_cli_releases_limit_and_distinguish_failures() {
    use serde_json::json;
    use std::io::{Read, Write};
    let source = native_cli_npm_source(vw_api_app_identity::AppId::Gemini).unwrap();
    let package = source.package;
    let releases = (0..110)
        .map(|patch| {
            let version = format!("0.1.{patch}");
            let entry = json!({"name":package,"version":version});
            (version, entry)
        })
        .collect::<serde_json::Map<_, _>>();
    let metadata = json!({"name":package, "versions":releases});
    let parsed = npm_release_versions(source, &metadata).unwrap();
    assert_eq!(parsed.len(), NATIVE_CLI_RELEASE_LIMIT);
    assert_eq!(parsed[0], "0.1.109");
    assert_eq!(parsed[49], "0.1.60");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (status, body, expected) in [
        ("200 OK", json!({"name":package,"versions":[]}), Err(UnknownReason::InvalidMetadata)),
        ("200 OK", json!({"name":"mismatch","versions":{}}), Err(UnknownReason::InvalidMetadata)),
        (
            "200 OK",
            json!({"name":package,"versions":{"1.0.0":{"name":"mismatch","version":"1.0.0"}}}),
            Err(UnknownReason::NoSuitableRelease),
        ),
        ("503 Unavailable", json!({}), Err(UnknownReason::Network)),
        ("200 OK", metadata, Ok(parsed)),
    ] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let registry = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let bytes = stream.read(&mut request).unwrap();
            assert!(
                String::from_utf8_lossy(&request[..bytes])
                    .starts_with("GET /@google%2fgemini-cli ")
            );
            let body = body.to_string();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        assert_eq!(npm_releases(&client, &registry, source).await, expected);
        server.join().unwrap();
    }
}
