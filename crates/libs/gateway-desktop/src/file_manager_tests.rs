use super::*;

#[tokio::test]
async fn remote_browser_and_proxied_requests_are_rejected_before_path_lookup() {
    for (ip, header) in [
        ("192.0.2.1:80", None),
        ("127.0.0.1:80", Some("origin")),
        ("127.0.0.1:80", Some("forwarded")),
        ("127.0.0.1:80", Some("x-forwarded-for")),
    ] {
        let mut headers = HeaderMap::new();
        if let Some(name) = header {
            headers.insert(name, "test".parse().unwrap());
        }
        let request = OpenRequest { action: FileManagerAction::Reveal, path: "relative".into() };
        let error =
            open_post(ConnectInfo(ip.parse().unwrap()), headers, Json(request)).await.unwrap_err();
        assert_eq!(error.status, StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn opening_a_directory_rejects_a_regular_file() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_str().unwrap().to_owned();
    assert!(show_path(path, FileManagerAction::OpenDirectory).await.is_err());
}
