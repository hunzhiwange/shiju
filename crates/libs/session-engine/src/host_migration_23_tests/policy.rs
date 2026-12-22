#[test]
fn agent_config_cleanup_fixed_skills_require_available_sources() {
    use agent_defaults::{DefaultSelection, DefaultsContext, resolve};
    use config_agent_profile::AgentDefault;
    use config_agent::AgentDefinitionConfig;
    let mut agent = AgentDefinitionConfig {
        allowed_skills: vec!["allowed".into()],
        ..AgentDefinitionConfig::default()
    };
    let context = DefaultsContext {
        skills: [("allowed".into(), true), ("outside".into(), true)].into(),
        ..Default::default()
    };
    agent.defaults.skills = AgentDefault::Fixed(vec![]);
    assert!(
        resolve(&agent, &DefaultSelection::default(), &DefaultSelection::default(), &context)
            .unwrap()
            .skills
            .is_empty()
    );
    agent.defaults.skills = AgentDefault::Fixed(vec!["outside".into()]);
    assert_eq!(
        resolve(&agent, &DefaultSelection::default(), &DefaultSelection::default(), &context)
            .unwrap()
            .skills,
        vec!["outside"]
    );
    for available in [None, Some(false)] {
        let mut context = DefaultsContext::default();
        if let Some(enabled) = available {
            context.skills.insert("outside".into(), enabled);
        }
        assert!(
            resolve(&agent, &DefaultSelection::default(), &DefaultSelection::default(), &context)
                .is_err()
        );
    }
}
