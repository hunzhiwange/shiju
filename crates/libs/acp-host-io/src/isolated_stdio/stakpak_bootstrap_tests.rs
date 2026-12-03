use super::*;

#[tokio::test]
async fn stakpak_bootstrap_returns_a_description_without_allowing_model_or_url_overrides() {
    for (params, accepted) in [
        (json!({"op":"describe"}), true),
        (json!({"op":"describe","model":"other"}), false),
        (json!({"op":"describe","url":"http://127.0.0.1"}), false),
        (json!({"op":"open","request":{"stream":true,"tools":[]}}), false),
        (json!({"op":"open","request":{"stream":true,"tool_choice":"auto"}}), false),
    ] {
        let (mut agent, host) = tokio::io::duplex(4096);
        let request = json!({"jsonrpc":"2.0","id":1,"method":METHOD,"params":params});
        agent.write_all(format!("{request}\n").as_bytes()).await.unwrap();
        agent.shutdown().await.unwrap();
        let result = serve_stakpak_session_pipe(host, |payload| async move {
            assert_eq!(payload, json!({"op":"describe"}));
            Ok(json!({"model":"host-selected","protocol":"chat","tools":false,"mcp":false,"skills":false}))
        }, std::future::pending()).await;
        assert_eq!(result.is_ok(), accepted);
        if accepted {
            let mut bytes = String::new();
            BufReader::new(agent).read_line(&mut bytes).await.unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&bytes).unwrap()["result"]["model"],
                "host-selected"
            );
        }
    }
}
