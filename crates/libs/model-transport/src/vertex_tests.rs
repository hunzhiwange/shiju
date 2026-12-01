use super::*;
use crate::credential::BoundCredential;

#[test]
fn model_connection_vertex_adc_binds_token_to_exact_resource_and_model() {
    for (protocol, model, unary_path, stream_path) in [
        (
            ModelProtocol::Gemini,
            "gemini-2.5-flash",
            "/publishers/google/models/gemini-2.5-flash:generateContent",
            "/publishers/google/models/gemini-2.5-flash:streamGenerateContent?alt=sse",
        ),
        (
            ModelProtocol::Messages,
            "claude-opus-4@20250514",
            "/publishers/anthropic/models/claude-opus-4@20250514:rawPredict",
            "/publishers/anthropic/models/claude-opus-4@20250514:streamRawPredict",
        ),
        (
            ModelProtocol::Chat,
            "openai/gpt-oss-120b-maas",
            "/endpoints/openapi/chat/completions",
            "/endpoints/openapi/chat/completions",
        ),
    ] {
        let target = Target::new("vertex-project", "europe-west4", model, protocol).unwrap();
        let base = "https://europe-west4-aiplatform.googleapis.com/v1/projects/vertex-project/locations/europe-west4";
        let unary = target.url(false);
        let stream = target.url(true);
        assert_eq!(unary.as_str(), format!("{base}{unary_path}"));
        assert_eq!(stream.as_str(), format!("{base}{stream_path}"));
        let mut endpoint = ProtocolEndpoint {
            protocol,
            authentication: ProtocolAuthentication::OAuthBearer {},
            url: unary.to_string(),
            deployment: unary.to_string(),
            models: ProtocolModelScope::Models { ids: vec![model.into()] },
            evidence: vec![],
        };
        let credential = BoundCredential::vertex_adc(target, bearer("fixture-token").unwrap());
        for url in [unary, stream.clone()] {
            let headers = credential.headers(&endpoint, &url).unwrap();
            assert_eq!(headers[header::AUTHORIZATION], "Bearer fixture-token");
            assert!(headers[header::AUTHORIZATION].is_sensitive());
        }
        for (project, location) in [("other-project", "europe-west4"), ("vertex-project", "global")]
        {
            let foreign = Target::new(project, location, model, protocol).unwrap().url(true);
            assert_eq!(credential.headers(&endpoint, &foreign).unwrap_err(), StatusCode::FORBIDDEN);
        }
        endpoint.models = ProtocolModelScope::Models { ids: vec!["other-model".into()] };
        assert_eq!(credential.headers(&endpoint, &stream).unwrap_err(), StatusCode::FORBIDDEN);
    }
}
