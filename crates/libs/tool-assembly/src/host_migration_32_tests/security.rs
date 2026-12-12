//! toolset 安全上下文测试。
//!
//! 验证 full-access 放开当前工具执行的完整安全策略。

use crate::security::security_for_tool_context;
use agent_config::runtime_schema::Config;
use agent_security::ShellRedirectPolicy;
type ToolUseContext = tool_context::context::ToolUseContext<super::host::Host>;
use std::path::PathBuf;

#[test]
fn full_access_context_disables_workspace_only_for_tool_security() {
    let workspace_dir = PathBuf::from("/tmp/vw-toolset-full-access-workspace");
    let mut config = Config { workspace_dir: workspace_dir.clone(), ..Config::default() };
    config.autonomy.workspace_only = true;

    let security =
        security_for_tool_context(&config, &workspace_dir, &ToolUseContext::new("test", None));
    assert!(security.workspace_only, "default tool security should remain workspace_only");

    let full_access_context = ToolUseContext::new("test", None).with_full_access_enabled(true);
    let full_access_security =
        security_for_tool_context(&config, &workspace_dir, &full_access_context);

    assert!(
        !full_access_security.workspace_only,
        "full access must disable workspace_only for the current tool execution context"
    );
    assert!(full_access_security.forbidden_paths.is_empty());
    assert!(!full_access_security.require_approval_for_medium_risk);
    assert!(!full_access_security.block_high_risk_commands);
    assert!(full_access_security.allow_unsafe_shell_patterns);
    assert!(!full_access_security.bash_security_enabled);
}

#[test]
fn full_access_context_allows_high_risk_curl_request() {
    let workspace_dir = PathBuf::from("/tmp/vw-toolset-full-access-workspace");
    let mut config = Config { workspace_dir: workspace_dir.clone(), ..Config::default() };
    config.security.bash.enabled = true;
    let command = "curl --location 'http://example.com/api?access_key=test' \
        --header 'Content-Type: application/x-www-form-urlencoded' \
        --header 'Cookie: session=test-session' \
        --data 'company_id=123&company_name=test'";

    let security =
        security_for_tool_context(&config, &workspace_dir, &ToolUseContext::new("test", None));
    assert!(security.validate_command_execution(command, false).is_err());

    let full_access_context = ToolUseContext::new("test", None).with_full_access_enabled(true);
    let full_access_security =
        security_for_tool_context(&config, &workspace_dir, &full_access_context);

    assert!(full_access_security.validate_command_execution(command, false).is_ok());
}

#[test]
fn full_access_context_allows_shell_paths_outside_workspace() {
    let workspace_dir = PathBuf::from("/tmp/vw-toolset-full-access-workspace");
    let mut config = Config { workspace_dir: workspace_dir.clone(), ..Config::default() };
    config.security.bash.enabled = true;
    config.autonomy.workspace_only = true;
    let command = "cat /etc/hosts";

    let security =
        security_for_tool_context(&config, &workspace_dir, &ToolUseContext::new("test", None));
    assert!(security.validate_command_execution(command, false).is_err());

    let full_access_context = ToolUseContext::new("test", None).with_full_access_enabled(true);
    let full_access_security =
        security_for_tool_context(&config, &workspace_dir, &full_access_context);

    assert!(full_access_security.validate_command_execution(command, false).is_ok());
}

#[test]
fn full_access_context_bypasses_all_bash_security_checks() {
    let workspace_dir = PathBuf::from("/tmp/vw-toolset-full-access-workspace");
    let mut config = Config { workspace_dir: workspace_dir.clone(), ..Config::default() };
    config.security.bash.enabled = true;
    let command = "for item in {one,two}; do ls /Users/xiangmin/.shiju-harness/skills/$item; done";

    let security =
        security_for_tool_context(&config, &workspace_dir, &ToolUseContext::new("test", None));
    assert!(security.validate_command_execution(command, false).is_err());

    let full_access_context = ToolUseContext::new("test", None).with_full_access_enabled(true);
    let full_access_security =
        security_for_tool_context(&config, &workspace_dir, &full_access_context);

    assert!(full_access_security.validate_command_execution(command, false).is_ok());
}

#[test]
fn full_access_context_preserves_and_allows_redirected_shell_command() {
    let workspace_dir = PathBuf::from("/tmp/vw-toolset-full-access-workspace");
    let mut config = Config { workspace_dir: workspace_dir.clone(), ..Config::default() };
    config.security.bash.enabled = true;
    let command = "printf redirected > /tmp/vw-full-access-output";
    let full_access_context = ToolUseContext::new("test", None).with_full_access_enabled(true);

    let security = security_for_tool_context(&config, &workspace_dir, &full_access_context);

    assert_eq!(security.shell_redirect_policy, ShellRedirectPolicy::Allow);
    assert_eq!(security.apply_shell_redirect_policy(command), command);
    assert!(security.validate_command_execution(command, false).is_ok());
}

#[test]
fn agcollab_delegated_security_intersects_parent_and_role() {
    use agent_security::{AutonomyLevel, SecurityPolicy};
    use std::sync::Arc;
    let root = PathBuf::from("/tmp/agcollab-security");
    let mut config = Config { workspace_dir: root.clone(), ..Config::default() };
    config.autonomy.allowed_commands = vec!["git".into(), "ls".into()];
    let baseline = security_for_tool_context(&config, &root, &ToolUseContext::new("parent", None));
    let parent_security = SecurityPolicy {
        autonomy: AutonomyLevel::ReadOnly,
        workspace_only: true,
        allowed_commands: vec!["git".into()],
        forbidden_paths: vec!["private".into()],
        ..baseline.as_ref().clone()
    };
    let parent = Arc::new(
        ToolUseContext::new("parent", Some(root.to_string_lossy().into_owned()))
            .with_security(Arc::new(parent_security))
            .for_child("child".into(), vec!["file_read".into()]),
    );
    let child = tool_context::context::scope_tool_use_context_sync(parent, || {
        ToolUseContext::new("child", Some(root.to_string_lossy().into_owned()))
            .inherit_delegated_authority()
    });
    let security = security_for_tool_context(&config, &root, &child);
    assert_eq!(security.autonomy, AutonomyLevel::ReadOnly);
    assert!(security.workspace_only);
    assert_eq!(security.allowed_commands, vec!["git"]);
    assert!(security.forbidden_paths.contains(&"private".into()));
    assert!(!child.full_access_enabled());
}

fn coding_specs(
    context: &ToolUseContext,
    security: &agent_security::SecurityPolicy,
    excluded: &str,
) -> Vec<crate::ToolSpec> {
    let mut specs =
        ["file_read", "apply_patch", "tool_search", "glob", "grep", "file_edit", "file_write"]
            .into_iter()
            .map(|id| crate::ToolSpec::new(id, id, serde_json::json!({})))
            .collect::<Vec<_>>();
    specs
        .push(crate::ToolSpec::new("bash", "shell", serde_json::json!({})).with_aliases(["shell"]));
    specs.retain(|spec| spec.id != excluded);
    let turn = crate::exposure::TurnToolExposure::new(context, "");
    let mut authorized = turn.apply(specs);
    turn.defer_coding_tools(&mut authorized, context, Some(security));
    authorized
}

#[test]
fn file_tools_stay_direct_without_permitted_path_and_content_search() {
    use agent_security::{AutonomyLevel, SecurityPolicy};
    let context = ToolUseContext::new("coding", None);
    let direct = |specs: Vec<crate::ToolSpec>| {
        for id in ["glob", "grep", "file_edit", "file_write"] {
            assert!(specs.iter().any(|spec| spec.id == id && spec.exposure.is_direct()), "{id}");
        }
    };
    for excluded in ["bash", "tool_search", "apply_patch", "file_read"] {
        direct(coding_specs(&context, &SecurityPolicy::default(), excluded));
    }
    for commands in [vec![], vec!["git"], vec!["find"], vec!["grep"]] {
        let policy = SecurityPolicy {
            allowed_commands: commands.into_iter().map(String::from).collect(),
            ..SecurityPolicy::default()
        };
        direct(coding_specs(&context, &policy, ""));
    }
    let readonly =
        SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..SecurityPolicy::default() };
    direct(coding_specs(&context, &readonly, ""));
    let coder = context.clone().with_agent_name("coder");
    direct(coding_specs(&coder, &readonly, ""));
    let reviewer = context.clone().with_agent_name("reviewer");
    let review = coding_specs(&reviewer, &readonly, "");
    for id in ["file_read", "glob", "grep"] {
        assert!(review.iter().any(|spec| spec.id == id && spec.exposure.is_direct()), "{id}");
    }
    for id in ["bash", "apply_patch", "file_edit", "file_write"] {
        assert!(review.iter().any(|spec| spec.id == id && spec.exposure.is_deferred()), "{id}");
    }
    direct(coding_specs(&context.as_task_reply(), &SecurityPolicy::default(), ""));
}

#[test]
fn direct_batch_and_search_respect_readonly_delegation_and_native_denials() {
    use crate::exposure::TurnToolExposure;
    use crate::tool_search::ToolDiscoverySession;
    use agent_defaults::{DefaultSelection, DefaultsContext};
    use agent_security::{AutonomyLevel, SecurityPolicy};
    use serde_json::json;

    let first = |turn: TurnToolExposure| {
        let specs = ["tool_search", "batch", "glob", "grep", "memory_recall"]
            .map(|id| crate::ToolSpec::new(id, id, json!({})));
        let mut ids = ToolDiscoverySession::new(turn.apply(specs.to_vec()))
            .exposed_specs()
            .into_iter()
            .map(|spec| spec.id)
            .collect::<Vec<_>>();
        ids.sort();
        ids
    };
    let main = ToolUseContext::new("main", None);
    assert_eq!(
        first(TurnToolExposure::new(&main, "")),
        ["batch", "glob", "grep", "tool_search"]
    );
    let readonly = SecurityPolicy { autonomy: AutonomyLevel::ReadOnly, ..Default::default() };
    let read_tools = ["glob", "grep", "tool_search"];
    assert_eq!(
        first(TurnToolExposure::new(&main, "").with_session_security(Some(&readonly))),
        read_tools
    );
    let review = main.clone().with_security(std::sync::Arc::new(readonly));
    assert_eq!(first(TurnToolExposure::new(&review, "")), read_tools);
    let child = main.clone().for_child(
        "child".into(),
        ["tool_search", "batch", "glob", "grep", "memory_recall"].map(String::from).to_vec(),
    );
    assert_eq!(first(TurnToolExposure::new(&child, "")), read_tools);

    let policy = agent_defaults::resolve(
        &config_agent::builtin_agent_config("main").unwrap(),
        &DefaultSelection {
            permission: Some(json!({"*":"allow","tool_search":"deny","batch":"deny"})),
            ..Default::default()
        },
        &DefaultSelection::default(),
        &DefaultsContext {
            permission_ceiling: permission_runtime::next::from_config(&json!({"*":"allow"})),
            ..Default::default()
        },
    )
    .unwrap();
    let denied = main.with_native_permission(std::sync::Arc::new(policy));
    assert_eq!(
        first(TurnToolExposure::new(&denied, "")),
        ["glob", "grep", "memory_recall"]
    );
}

#[test]
fn shell_alias_approval_or_denial_keeps_all_file_tools_direct() {
    use agent_defaults::{DefaultSelection, DefaultsContext};
    use serde_json::json;
    for action in ["ask", "deny"] {
        let policy = agent_defaults::resolve(
            &config_agent::builtin_agent_config("main").unwrap(),
            &DefaultSelection {
                permission: Some(json!({"*": "allow", "shell": action})),
                ..Default::default()
            },
            &DefaultSelection::default(),
            &DefaultsContext {
                permission_ceiling: permission_runtime::next::from_config(&json!({"*": "allow"})),
                ..Default::default()
            },
        )
        .unwrap();
        let context =
            ToolUseContext::new("coding", None).with_native_permission(std::sync::Arc::new(policy));
        let specs = coding_specs(&context, &agent_security::SecurityPolicy::default(), "");
        assert!(specs.iter().all(|spec| spec.exposure.is_direct()));
    }
}

#[test]
fn refresh_restores_file_tools_when_shell_disappears() {
    use crate::tool_search::ToolDiscoverySession;
    let context = ToolUseContext::new("coding", None);
    let mut policy = agent_security::SecurityPolicy::default();
    policy.autonomy = agent_security::AutonomyLevel::Full;
    policy.allowed_commands = vec!["find".into(), "grep".into()];
    let session = ToolDiscoverySession::new(coding_specs(&context, &policy, ""));
    assert!(session.authorizes("grep"));
    assert!(!session.exposed_specs().iter().any(|spec| spec.id == "grep"));
    let refreshed = session.rebase(coding_specs(&context, &policy, "bash"));
    assert!(!refreshed.authorizes("bash"));
    assert!(refreshed.exposed_specs().iter().any(|spec| spec.id == "grep"));
}
