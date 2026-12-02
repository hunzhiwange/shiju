use super::*;

#[test]
fn model_connections_end_to_end_authorization_and_refresh_keep_the_project_selection() {
    Fixture::with(|fixture| {
        fixture.state.directory = Some(PROJECT_DIRECTORY.into());
        fixture.state.loading = true;
        drop(fixture.update(SettingsMessage::ProvidersRefreshed(None, Err("old scope".into()))));
        assert!(fixture.state.loading);
        assert!(fixture.state.save_error.is_none());
        fixture.state.loading = false;
        let start = fixture.update(SettingsMessage::ProviderConnectOpen(PROVIDER.into())).0;
        let start = fixture.run(start);
        fixture.exchange(
            "GET /v1/provider/connection-methods",
            json!([
                {"provider_id":PROVIDER,"method_id":"api-key","label":"API key","kind":"api_key"},
                {"provider_id":PROVIDER,"method_id":"chatgpt-token-sharing","label":"Subscription",
                 "kind":"browser","trusted_login_hosts":["login.fixture.invalid"],
                 "capabilities":["reauthorize"]},
                {"provider_id":"different-provider","method_id":"device","label":"Device","kind":"device_code"}
            ]),
        );
        drop(fixture.finish(start));
        let modal = fixture.state.connect_modal.as_ref().unwrap();
        assert_eq!(modal.methods.len(), 2);
        let paid = summary("paid-1", "api-key", true);
        let plan = summary("plan-1", "chatgpt-token-sharing", false);
        fixture.state.connections = serde_json::from_value(json!([paid, plan])).unwrap();

        let authorize = fixture.event(ConnectionEvent::Reauthorize("plan-1".into())).0;
        let authorize = fixture.run(authorize);
        let input = fixture.exchange(
            "POST /v1/provider/connections",
            json!({"state":"pending","flow":{"state":"pending","flow_id":"fixture-browser",
                "expires_at_ms":chrono::Utc::now().timestamp_millis()+90_000,"retry_after_seconds":1},
                "challenge":{"verification_url":LOGIN}}),
        );
        assert_eq!(input["provider_id"], PROVIDER);
        assert_eq!(input["method_id"], "chatgpt-token-sharing");
        assert_eq!(input["input"], json!({"connection_id":"plan-1"}));

        let poll = fixture.finish(authorize);
        let poll = fixture.run(poll);
        fixture.exchange(
            "GET /v1/provider/connections/flows/chatgpt-token-sharing/fixture-browser",
            json!({"state":"connected","connection":plan}),
        );
        let refresh = fixture.finish(poll);
        let pending = fixture.run(refresh);
        let connections = json!([paid, plan]);
        fixture.exchange("GET /v1/provider/connections", connections.clone());
        fixture.exchange("GET /v1/provider/connections", connections.clone());
        fixture.finish_refresh(pending, &connections);
        assert_eq!(fixture.models.catalog_directory.as_deref(), Some(PROJECT_DIRECTORY));
        assert!(fixture.state.connections[0].selected);
        assert!(!fixture.state.connections[1].selected);

        let reopen = fixture.update(SettingsMessage::ProviderConnectOpen(PROVIDER.into())).0;
        let pending = fixture.run(reopen);
        fixture.exchange("GET /v1/provider/connection-methods", methods());
        drop(fixture.finish(pending));
        let select = fixture.event(ConnectionEvent::Use("plan-1".into())).0;
        let pending = fixture.run(select);
        let paid = summary("paid-1", "api-key", false);
        let plan = summary("plan-1", "chatgpt-token-sharing", true);
        fixture.exchange("POST /v1/provider/connections/plan-1/select", plan.clone());
        let refresh = fixture.finish(pending);
        fixture.refresh(refresh, json!([paid, plan]));
        assert!(!fixture.state.connections[0].selected);
        assert!(fixture.state.connections[1].selected);
        assert!(fixture.requests.try_recv().is_err());
    });
}
