use super::plan::{Action::*, *};
use vw_api_session::{CollaborationAgent, CollaborationModelSource};

fn agent(key: &str) -> CollaborationAgent {
    CollaborationAgent {
        key: key.into(),
        display_name: key.into(),
        runtime: "native".into(),
        effective_model: Some("provider/model".into()),
        model_source: CollaborationModelSource::Inherited,
        unavailable_reason: None,
    }
}

fn request() -> Requirements {
    Requirements {
        catalog: vec![agent("astra"), agent("neon")],
        roles: vec![(Review, "astra".into()), (Implement, "neon".into())],
        evidence: vec![],
        source: "proposal".into(),
        version: 1,
        allow_revision: true,
        require_recheck: false,
    }
}

fn node(id: &str, action: Action, role: Option<(&str, usize)>, input: &str) -> Node {
    Node {
        id: id.into(),
        action,
        agent: role.map(|r| r.0.into()),
        occurrence: role.map(|r| r.1),
        input: input.into(),
        dependencies: if input == "proposal" { vec![] } else { vec![input.into()] },
        return_to: None,
    }
}

fn direct() -> Vec<Node> {
    vec![
        node("r", Review, Some(("astra", 1)), "proposal"),
        node("i", Implement, Some(("neon", 2)), "r"),
        node("s", Summarize, None, "i"),
    ]
}

fn revision(recheck: bool) -> Vec<Node> {
    let mut nodes = direct();
    nodes[0].return_to = Some("v".into());
    nodes.insert(1, node("v", Revise, None, "r"));
    if recheck {
        let mut check = node("c", Recheck, Some(("astra", 1)), "v");
        check.return_to = Some("v".into());
        nodes.insert(2, check);
    }
    let input = if recheck { "c" } else { "v" };
    let i = nodes.len() - 2;
    nodes[i] = node("i", Implement, Some(("neon", 2)), input);
    nodes
}

fn reject(nodes: Vec<Node>, expected: Reject) {
    assert_eq!(validate(nodes, &request()).unwrap_err(), expected);
}

#[test]
fn collab_18_pass_direct_and_conditional_bypass() {
    let plan = validate(direct(), &request()).unwrap();
    assert_eq!(
        plan.steps().iter().map(|s| s.key.step_id.as_str()).collect::<Vec<_>>(),
        ["r", "i", "s"]
    );
    let mut conditional = validate(revision(false), &request()).unwrap();
    conditional.passed(&conditional.steps()[0].key.clone()).unwrap();
    assert_eq!(conditional.steps(), plan.steps());
}

#[test]
fn collab_18_changes_then_implementation() {
    let plan = validate(revision(false), &request()).unwrap();
    assert_eq!(plan.steps()[2].dependencies, [plan.steps()[1].key.clone()]);
    assert_eq!(plan.steps()[2].key.version, 2);
    assert_eq!(plan.steps()[1].key.version, 1);
}

#[test]
fn collab_18_recheck_retry_rekeys_only_downstream() {
    let mut req = request();
    req.require_recheck = true;
    let mut plan = validate(revision(true), &req).unwrap();
    let first = plan.steps()[0].key.clone();
    let check = plan.steps()[2].key.clone();
    assert_eq!(plan.steps()[3].dependencies, [check.clone()]);
    plan.returned(&first, "report1", "content1", Some(2)).unwrap();
    assert_eq!(plan.returned(&check, "report2", "content1", Some(2)), Err(Reject::NoProgress));
    assert_eq!(plan.returned(&check, "report2", "content2", None), Err(Reject::Budget));
    plan.returned(&check, "report2", "content2", Some(2)).unwrap();
    assert_eq!(plan.steps()[1].dependencies, [check.clone()]);
    assert_eq!(plan.steps()[2].key.attempt, 2);
    assert_eq!(plan.steps()[3].key.version, 3);
    assert_eq!(plan.steps()[4].dependencies, [plan.steps()[3].key.clone()]);
    assert_eq!(plan.returned(&check, "report3", "content3", Some(3)), Err(Reject::Stale));
    assert_eq!(plan.returns()[1].reason, "report2");
    assert_eq!(validate(revision(false), &req).unwrap_err(), Reject::MissingRecheck);
}

#[test]
fn collab_18_binding_and_order() {
    let mut nodes = direct();
    nodes[0].agent = Some("neon".into());
    reject(nodes, Reject::Role);
    reject(
        vec![node("i", Implement, Some(("neon", 1)), "proposal"), node("s", Summarize, None, "i")],
        Reject::Role,
    );
    let mut req = request();
    req.roles.insert(1, (Review, "astra".into()));
    let mut nodes = direct();
    nodes.insert(1, node("r2", Review, Some(("astra", 2)), "r"));
    nodes[2] = node("i", Implement, Some(("neon", 3)), "r2");
    validate(nodes.clone(), &req).unwrap();
    nodes[1].occurrence = Some(1);
    assert_eq!(validate(nodes, &req).unwrap_err(), Reject::Role);
}

#[test]
fn collab_18_unbound_requires_unique_available_evidence() {
    let mut req = request();
    req.roles.clear();
    let mut nodes = direct();
    assert_eq!(validate(nodes.clone(), &req).unwrap_err(), Reject::Role);
    nodes[0].occurrence = None;
    nodes[1].occurrence = None;
    assert_eq!(validate(nodes.clone(), &req).unwrap_err(), Reject::Role);
    req.evidence = vec![(Review, "astra".into()), (Implement, "neon".into())];
    validate(nodes.clone(), &req).unwrap();
    let mut other = agent("other");
    other.display_name = "astra".into();
    req.catalog.push(other);
    assert_eq!(validate(nodes.clone(), &req).unwrap_err(), Reject::Ambiguous);
    req.catalog.pop();
    req.catalog[0].unavailable_reason = Some(vw_api_session::CollaborationError::Denied);
    assert_eq!(validate(nodes, &req).unwrap_err(), Reject::Unavailable);
}

#[test]
fn collab_18_graph_rejections() {
    let mut nodes = direct();
    nodes[1].id = "r".into();
    reject(nodes, Reject::Duplicate);
    let mut nodes = direct();
    nodes[0].dependencies.push("i".into());
    reject(nodes, Reject::Cycle);
    let mut nodes = direct();
    nodes[1].input = "missing".into();
    reject(nodes, Reject::Input);
    let mut nodes = direct();
    nodes[2] = node("s", Summarize, None, "r");
    reject(nodes, Reject::Disconnected);
    let mut nodes = direct();
    nodes[0].return_to = Some("i".into());
    reject(nodes, Reject::ReturnTarget);
    let mut nodes = revision(true);
    nodes[2].return_to = Some("r".into());
    reject(nodes, Reject::ReturnTarget);
}

#[test]
fn collab_18_no_external_action_or_tool_scope() {
    for (field, value) in [("action", "device"), ("tools", "write"), ("device", "remote")] {
        let mut json = serde_json::to_value(direct()).unwrap();
        json[0][field] = value.into();
        assert!(serde_json::from_value::<Vec<Node>>(json).is_err());
    }
}

#[test]
fn collab_18_rejects_early_implementation_and_cross_version_inputs() {
    let mut nodes = direct();
    nodes[1] = node("i", Implement, Some(("neon", 2)), "proposal");
    nodes[2].dependencies.push("r".into());
    reject(nodes, Reject::Order);
    let mut nodes = revision(false);
    nodes[2].dependencies.push("r".into());
    reject(nodes, Reject::Stale);
    let mut req = request();
    req.allow_revision = false;
    assert_eq!(validate(revision(false), &req).unwrap_err(), Reject::ReturnTarget);
    let mut nodes = revision(false);
    nodes[1].dependencies.push("i".into());
    reject(nodes, Reject::Cycle);
}

#[test]
fn collab_18_explicit_recheck_and_verification() {
    let mut req = request();
    req.require_recheck = true;
    req.roles.insert(1, (Recheck, "astra".into()));
    req.roles.push((Verify, "astra".into()));
    let mut nodes = revision(true);
    nodes[2].occurrence = Some(2);
    nodes[3].occurrence = Some(3);
    nodes.insert(4, node("test", Verify, Some(("astra", 4)), "i"));
    nodes[5] = node("s", Summarize, None, "test");
    let mut plan = validate(nodes, &req).unwrap();
    let review = plan.steps()[0].key.clone();
    plan.passed(&review).unwrap();
    assert_eq!(plan.steps()[1].dependencies, [review]);
    assert_eq!(plan.steps()[2].dependencies, [plan.steps()[1].key.clone()]);
    assert_eq!(plan.steps()[4].dependencies, [plan.steps()[3].key.clone()]);
}
