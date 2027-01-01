use super::catalog::*;
use config_agent::AgentDefinitionConfig;
use config_agent_profile::{AgentDefault, AgentModelReference, AgentRuntime};
use vw_api_session::{CollaborationError as Error, CollaborationModelSource as Source};

fn worker() -> AgentDefinitionConfig {
    AgentDefinitionConfig {
        label: Some("Twin".into()),
        allow_as_subagent: true,
        enabled: true,
        system_prompt: Some("private".into()),
        ..Default::default()
    }
}

#[test]
fn primary_profiles_are_candidates_by_default_and_respect_explicit_opt_out() {
    let mut config = config_aggregate::Config::default();
    for key in ["main", "shiju-butler", "shiju-native", "acp-antigravity"] {
        let mut role = candidates(&config).remove(key).expect(key);
        assert!(role.enabled && role.allow_as_subagent && role.max_depth > 0);
        role.allow_as_subagent = false;
        config.agents.insert(key.into(), role);
        assert!(!candidates(&config).contains_key(key));
    }
}

#[test]
fn collab_08_same_label_keys_and_public_fields() {
    let mut config = config_aggregate::Config::default();
    config.agents.insert("east".into(), worker());
    config.agents.insert("west".into(), worker());
    let mut rows = candidates(&config)
        .into_iter()
        .filter(|(key, _)| matches!(key.as_str(), "east" | "west"))
        .map(|(key, agent)| describe(key, &agent, Some("p/m"), None).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.pop().unwrap().key, "west");
    assert_eq!(
        serde_json::to_value(&rows[0]).unwrap(),
        serde_json::json!({"key":"east","display_name":"Twin","runtime":"native","effective_model":"p/m","model_source":"inherited","unavailable_reason":null})
    );
}

#[test]
fn collab_08_rechecks_disabled_hidden_and_revoked() {
    let mut config = config_aggregate::Config::default();
    config.agents.insert("east".into(), worker());
    assert!(candidates(&config).contains_key("east"));
    for edit in ["disabled", "hidden", "revoked", "depth"] {
        let mut agent = worker();
        match edit {
            "disabled" => agent.enabled = false,
            "hidden" => agent.hidden = true,
            "revoked" => agent.allow_as_subagent = false,
            _ => agent.max_depth = 0,
        }
        config.agents.insert("east".into(), agent);
        assert!(!candidates(&config).contains_key("east"));
    }
    assert_eq!(parent_allowed("reviewer", &worker()), Err(Error::Denied));
    assert_eq!(parent_allowed("main", &worker()), Ok(()));
}

#[test]
fn collab_08_model_priority_conflict_and_acp() {
    let mut agent = worker();
    agent.defaults.model =
        AgentDefault::Fixed(AgentModelReference { provider: "p".into(), model: "fixed".into() });
    let row = |a: &AgentDefinitionConfig, parent| describe("east".into(), a, parent, None).unwrap();
    assert_eq!(row(&agent, None).model_source, Source::Default);
    assert_eq!(row(&agent, None).effective_model.as_deref(), Some("p/fixed"));
    assert_eq!(row(&agent, Some("p/parent")).effective_model.as_deref(), Some("p/parent"));
    agent.force_model_selection = true;
    assert_eq!(row(&agent, None).unavailable_reason, Some(Error::MissingModel));
    agent.provider = "p".into();
    agent.model = "forced".into();
    assert_eq!(row(&agent, Some("p/parent")).effective_model.as_deref(), Some("p/forced"));
    assert_eq!(describe("east".into(), &agent, None, Some("p/other")), Err(Error::ModelConflict));
    agent.runtime = AgentRuntime::Acp { backend: "employee-acp".into() };
    assert_eq!(row(&agent, None).unavailable_reason, Some(Error::InsufficientCapability));
}

#[test]
fn collab_25_only_owner_approval_with_session_model() {
    use vw_api_acp_model::acp_model_source::AcpModelSource::*;
    let mut role = worker();
    for backend in ["employee-acp", "native_cli", "codex", "p/m", "unknown", "nova"] {
        role.runtime = AgentRuntime::Acp { backend: backend.into() };
        let row = describe("custom".into(), &role, Some("p/m"), None).unwrap();
        if backend == "nova" {
            assert_eq!(row.effective_model.as_deref(), Some("p/m"));
            assert_eq!(row.unavailable_reason, None);
            assert_eq!(row.runtime, "acp");
        } else {
            assert_eq!(row.unavailable_reason, Some(Error::InsufficientCapability));
        }
    }
    assert_eq!(
        crate::acp_options::controlled_backend("nova", CliLocal),
        Err(Error::InsufficientCapability)
    );
    assert_eq!(crate::acp_options::controlled_backend("nova", SessionModel), Ok(()));
    for model in ["acp/nova", "nova", "p/", "/m"] {
        assert_eq!(
            describe("custom".into(), &role, Some(model), None).unwrap().unavailable_reason,
            Some(Error::MissingModel)
        );
    }
}
