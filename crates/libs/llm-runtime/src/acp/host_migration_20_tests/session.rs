use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use tokio::sync::{Mutex, watch};
use acp_types::{
    AcpSessionOptions,
    AuthPolicy,
    NonInteractivePermissionPolicy,
    PermissionMode,
};

use agent_config as config;

use super::*;
use super::super::session::{should_abort, acp_session_name, close_cached_acp_client_if_unshared};
use super::super::cache::ACP_CLIENT_CACHE;

static CACHE_LOCK: Mutex<()> = Mutex::const_new(());

fn acp_config(command: &str) -> config::schema::AcpAgentConfig {
    config::schema::AcpAgentConfig {
        command: command.to_string(),
        args: vec!["--stdio".to_string()],
        env: HashMap::new(),
    }
}

fn parsed_options() -> ParsedAcpOptions {
    ParsedAcpOptions {
        runtime_identity: None,
        desktop_workspace: None,
        skill_mounts: Vec::new(),
        skill_view: None,
        mcp_servers: Vec::new(),
        workflow_mcp: None,
        permission_mode: Some(PermissionMode::DenyAll),
        full_access: false,
        non_interactive_permissions: Some(NonInteractivePermissionPolicy::Fail),
        auth_policy: Some(AuthPolicy::Fail),
        session_mode: Some("plan".to_string()),
        session_options: Some(AcpSessionOptions {
            model: Some("gpt-5".to_string()),
            allowed_tools: Some(vec![" shell ".to_string(), "".to_string(), "edit".to_string()]),
            max_turns: Some(7),
        }),
        claude_settings: Default::default(),
        session_config_options: vec![("reasoning_effort".to_string(), "high".to_string())],
    }
}


#[test]
fn should_abort_reflects_watch_receiver_state() {
    assert!(!should_abort(None));

    let (tx, rx) = watch::channel(false);
    assert!(!should_abort(Some(&rx)));

    tx.send(true).expect("watch receiver should be open");
    assert!(should_abort(Some(&rx)));
}

#[test]
fn acp_session_name_trims_and_namespaces_non_empty_ids() {
    assert_eq!(acp_session_name("  local-1  ").as_deref(), Some("vw-session:local-1"));
    assert_eq!(acp_session_name(" \n\t "), None);
}

#[test]
fn cache_key_is_stable_and_includes_behavioral_inputs() {
    let mut cfg = acp_config("agent");
    cfg.args.push("--fast".to_string());
    cfg.env.insert("B".to_string(), "2".to_string());
    cfg.env.insert("A".to_string(), "1".to_string());

    let key = acp_client_cache_key("custom", &cfg, Path::new("/tmp/project"), &parsed_options());
    assert_eq!(key.len(), 64);
    assert!(key.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(
        key,
        acp_client_cache_key("custom", &cfg, Path::new("/tmp/project"), &parsed_options())
    );
    let mut changed = cfg.clone();
    changed.args.push("--different".into());
    assert_ne!(
        key,
        acp_client_cache_key("custom", &changed, Path::new("/tmp/project"), &parsed_options())
    );
    assert_ne!(
        key,
        acp_client_cache_key("other", &cfg, Path::new("/tmp/project"), &parsed_options())
    );
    assert_ne!(key, acp_client_cache_key("custom", &cfg, Path::new("/other"), &parsed_options()));
}

#[test]
fn cache_key_is_stable_across_environment_insertion_order() {
    let mut first = acp_config("agent");
    first.env.insert("B".to_string(), "2".to_string());
    first.env.insert("A".to_string(), "1".to_string());

    let mut second = acp_config("agent");
    second.env.insert("A".to_string(), "1".to_string());
    second.env.insert("B".to_string(), "2".to_string());

    assert_eq!(
        acp_client_cache_key("custom", &first, Path::new("/tmp/project"), &parsed_options()),
        acp_client_cache_key("custom", &second, Path::new("/tmp/project"), &parsed_options())
    );
}

#[test]
fn cache_key_changes_when_session_behavior_changes() {
    let cfg = acp_config("agent");
    let cwd = Path::new("/tmp/project");
    let baseline = parsed_options();
    let baseline_key = acp_client_cache_key("custom", &cfg, cwd, &baseline);

    let mut changed = parsed_options();
    changed.auth_policy = Some(AuthPolicy::Skip);
    assert_ne!(baseline_key, acp_client_cache_key("custom", &cfg, cwd, &changed));

    let mut changed = parsed_options();
    changed.session_options.as_mut().expect("session options").max_turns = Some(8);
    assert_ne!(baseline_key, acp_client_cache_key("custom", &cfg, cwd, &changed));
}

#[test]
fn acp_client_cache_key_separates_full_access_policy() {
    let cfg = acp_config("agent");
    let cwd = Path::new("/tmp/project");
    let standard = parsed_options();
    let mut full_access = standard.clone();
    full_access.full_access = true;

    assert_ne!(
        acp_client_cache_key("custom", &cfg, cwd, &standard),
        acp_client_cache_key("custom", &cfg, cwd, &full_access)
    );
}


#[tokio::test]
async fn cached_client_is_reused_only_for_matching_keys() {
    let _guard = CACHE_LOCK.lock().await;
    ACP_CLIENT_CACHE.lock().clear();

    let cwd = Path::new("/tmp/project");
    let cfg = acp_config("agent");
    let options = parsed_options();

    let first = get_cached_acp_client("custom", &cfg, cwd, &options);
    let second = get_cached_acp_client("custom", &cfg, cwd, &options);
    assert!(Arc::ptr_eq(&first.client, &second.client));

    let mut changed_cfg = cfg.clone();
    changed_cfg.args.push("--other".to_string());
    let changed = get_cached_acp_client("custom", &changed_cfg, cwd, &options);
    assert!(!Arc::ptr_eq(&first.client, &changed.client));

    ACP_CLIENT_CACHE.lock().clear();
}

#[tokio::test]
async fn close_cached_client_removes_matching_unshared_entry() {
    let _guard = CACHE_LOCK.lock().await;
    ACP_CLIENT_CACHE.lock().clear();

    let entry = get_cached_acp_client(
        "custom",
        &acp_config("agent"),
        Path::new("/tmp/project"),
        &parsed_options(),
    );
    assert!(ACP_CLIENT_CACHE.lock().contains_key(&entry.key));

    close_cached_acp_client_if_unshared(&entry).await;

    assert!(!ACP_CLIENT_CACHE.lock().contains_key(&entry.key));
}

#[tokio::test]
async fn close_cached_client_keeps_entry_while_another_request_shares_it() {
    let _guard = CACHE_LOCK.lock().await;
    ACP_CLIENT_CACHE.lock().clear();

    let entry = get_cached_acp_client(
        "custom",
        &acp_config("agent"),
        Path::new("/tmp/project"),
        &parsed_options(),
    );
    let shared_client = entry.client.clone();

    close_cached_acp_client_if_unshared(&entry).await;

    let cache = ACP_CLIENT_CACHE.lock();
    let cached = cache.get(&entry.key).expect("shared client should remain cached");
    assert!(Arc::ptr_eq(cached, &shared_client));
    drop(cache);
    ACP_CLIENT_CACHE.lock().clear();
}

#[tokio::test]
async fn close_cached_client_keeps_replacement_for_stale_entry() {
    let _guard = CACHE_LOCK.lock().await;
    ACP_CLIENT_CACHE.lock().clear();

    let cfg = acp_config("agent");
    let options = parsed_options();
    let stale = get_cached_acp_client("custom", &cfg, Path::new("/tmp/project"), &options);
    let replacement = build_cached_acp_client("custom", &cfg, &options);
    ACP_CLIENT_CACHE.lock().insert(stale.key.clone(), replacement.clone());

    close_cached_acp_client_if_unshared(&stale).await;

    let cache = ACP_CLIENT_CACHE.lock();
    let cached = cache.get(&stale.key).expect("replacement should remain cached");
    assert!(Arc::ptr_eq(cached, &replacement));
    drop(cache);
    ACP_CLIENT_CACHE.lock().clear();
}


#[test]
fn acp_model_source_launch_profile_cache_never_contains_environment_secrets() {
    let cfg = config::schema::AcpAgentConfig {
        command: "agent".into(),
        env: std::collections::HashMap::from([("API_KEY".into(), "launch-secret-9".into())]),
        ..Default::default()
    };
    let first = super::acp_client_cache_key(
        "agent",
        &cfg,
        std::path::Path::new("/tmp"),
        &Default::default(),
    );
    assert!(!first.contains("launch-secret-9"));
    let mut rotated = cfg;
    rotated.env.insert("API_KEY".into(), "rotated-secret-9".into());
    assert_ne!(
        first,
        super::acp_client_cache_key(
            "agent",
            &rotated,
            std::path::Path::new("/tmp"),
            &Default::default()
        )
    );
}

#[tokio::test]
async fn agent_acp_defaults_reach_new_session_and_prompt() {

    let messages = serde_json::json!([
        {"role":"system","content":"agent rule"},
        {"role":"system","content":"<system-reminder>skill content</system-reminder>"},
        {"role":"user","content":"hello"}
    ]);
    for fresh in [false, true] {
        let prompt = super::super::replay::build_request_prompt(
            &messages,
            fresh,
            super::super::options::AcpReplayStrategy::Discard,
            3,
        );
        assert_eq!(prompt.matches("agent rule").count(), 1);
        assert_eq!(prompt.matches("skill content").count(), 1);
    }
    let temp = tempfile::tempdir().unwrap();
    let script = temp.path().join("peer.py");
    let capture = temp.path().join("requests.jsonl");
    std::fs::write(
        &script,
        r#"
import json, sys
for line in sys.stdin:
    r=json.loads(line)
    if 'id' not in r or 'method' not in r: continue
    with open(sys.argv[1],'a') as f: f.write(line)
    m=r['method']
    if m=='initialize': result={'protocolVersion':1,'agentCapabilities':{'loadSession':True,'sessionCapabilities':{'resume':{}}},'authMethods':[]}
    elif m=='session/new': result={'sessionId':'defaults'}
    elif m=='session/prompt':
        print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'defaults','path':sys.argv[1]+'.denied','content':'must not write'}}),flush=True)
        permission=json.loads(sys.stdin.readline())
        if 'error' not in permission: raise Exception('permission default did not deny write')
        result={'stopReason':'end_turn'}
    else: result={}
    print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}),flush=True)
"#,
    )
    .unwrap();
    let cfg = config::schema::AcpAgentConfig {
        command: "python3".into(),
        args: vec![script.display().to_string(), capture.display().to_string()],
        env: Default::default(),
    };
    let mut options = ParsedAcpOptions {
        permission_mode: Some(PermissionMode::DenyAll),
        mcp_servers: vec![agent_client_protocol::McpServer::Stdio(
            agent_client_protocol::McpServerStdio::new("selected", "fixture-mcp"),
        )],
        ..Default::default()
    };
    let key = acp_client_cache_key("fixture", &cfg, temp.path(), &options);
    let client = build_cached_acp_client("fixture", &cfg, &options);
    options.mcp_servers.clear();
    assert_ne!(key, acp_client_cache_key("fixture", &cfg, temp.path(), &options));
    options.permission_mode = Some(PermissionMode::ApproveReads);
    let reads_key = acp_client_cache_key("fixture", &cfg, temp.path(), &options);
    options.permission_mode = Some(PermissionMode::DenyAll);
    assert_ne!(reads_key, acp_client_cache_key("fixture", &cfg, temp.path(), &options));
    let session = client.client.create_session(temp.path()).await.unwrap();
    client.client.load_session(session.session_id.clone(), temp.path()).await.unwrap();
    client.client.resume_session(session.session_id.clone(), temp.path()).await.unwrap();
    let prompt = super::super::replay::build_request_prompt(
        &messages,
        false,
        super::super::options::AcpReplayStrategy::Discard,
        3,
    );
    client
        .client
        .run_prompt(
            acp_types::PromptRequest::new(temp.path().to_path_buf(), prompt)
                .with_session_strategy(acp_types::SessionStrategy::Load(session.session_id)),
            &mut |_| {},
        )
        .await
        .unwrap();
    client.client.close().await.unwrap();
    assert!(!capture.with_extension("jsonl.denied").exists());
    std::fs::copy(&capture, "/tmp/shiju-unified-acp-6-requests.jsonl").unwrap();
    let requests: Vec<serde_json::Value> = std::fs::read_to_string(capture)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for method in ["session/new", "session/load", "session/resume"] {
        let request = requests.iter().find(|r| r["method"] == method).unwrap();
        assert_eq!(request["params"]["mcpServers"][0]["name"], "selected");
    }
    let prompt = requests.iter().find(|r| r["method"] == "session/prompt").unwrap();
    let text = prompt["params"]["prompt"][0]["text"].as_str().unwrap();
    assert_eq!(text.matches("agent rule").count(), 1);
    assert_eq!(text.matches("skill content").count(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn acp_model_source_session_controls_managed_process_retires_with_readers() {
    let _cache_guard = CACHE_LOCK.lock().await;
    let root = tempfile::tempdir().unwrap();
    let script = root.path().join("agent.py");
    std::fs::write(&script, r#"
import json,sys
for line in sys.stdin:
    req=json.loads(line)
    if 'id' not in req: continue
    if req['method']=='initialize': result={'protocolVersion':1,'agentCapabilities':{},'authMethods':[]}
    elif req['method']=='session/new': result={'sessionId':'managed-retirement'}
    else: result={}
    print(json.dumps({'jsonrpc':'2.0','id':req['id'],'result':result}),flush=True)
"#).unwrap();
    let config = config::schema::AcpAgentConfig {
        command: "python3".into(),
        args: vec![script.to_string_lossy().into_owned()],
        env: std::collections::HashMap::from([(
            "VW_ACP_LAUNCH_REFERENCE".into(),
            "vw-session-model:retirement".into(),
        )]),
    };
    let entry =
        get_cached_acp_client("retirement", &config, root.path(), &ParsedAcpOptions::default());
    let info = entry.client.client.create_session(root.path()).await.unwrap();
    let observer = entry.client.clone();
    assert!(observer.client.session_capabilities(&info.session_id).is_some());
    close_cached_acp_client_if_unshared(&entry).await;
    assert!(!ACP_CLIENT_CACHE.lock().contains_key(&entry.key));
    assert!(observer.client.session_capabilities(&info.session_id).is_none());
}

#[test]
fn acp_skill_mount_outbound_cache_tracks_content_and_client_retains_view() {
    fn prepare(mounts: &[acp_types::SessionSkillMount], cwd: &Path, session: &str, security: &config_skills::SkillSecurityConfig) -> Result<Option<super::super::skill_mounts::MountedSkills>, crate::Error> {
        super::super::skill_mounts::MountedSkills::prepare(mounts, cwd, session, security, &Default::default())
    }
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("selected");
    std::fs::create_dir(&directory).unwrap();
    let source = directory.join("SKILL.md");
    std::fs::write(&source, "---\nname: selected\ndescription: fixture\n---\nfirst\n").unwrap();
    let mut options = ParsedAcpOptions {
        skill_mounts: vec![acp_types::SessionSkillMount {
            name: "selected".into(),
            path: directory.to_str().unwrap().into(),
        }],
        ..Default::default()
    };
    options.skill_view =
        prepare(&options.skill_mounts, temp.path(), "session", &Default::default())
            .unwrap();
    let cfg = acp_config("unused");
    let first = acp_client_cache_key("codex", &cfg, temp.path(), &options);
    let view = options.skill_view.as_ref().unwrap().0.clone();
    let root = view.root().to_path_buf();
    let weak = Arc::downgrade(&view);
    let client = build_cached_acp_client("codex", &cfg, &options);
    drop(view);
    std::fs::write(&source, "---\nname: selected\ndescription: fixture\n---\nsecond\n").unwrap();
    options.skill_view =
        prepare(&options.skill_mounts, temp.path(), "session", &Default::default())
            .unwrap();
    assert_ne!(first, acp_client_cache_key("codex", &cfg, temp.path(), &options));
    drop(options);
    assert!(weak.upgrade().is_some());
    assert!(root.exists());
    drop(client);
    assert!(weak.upgrade().is_none());
    assert!(!root.exists());
    assert!(source.exists());
}

#[test]
fn acp_onboarding_deepagents_cache_key_preserves_tool_set_identity() {
    let config = acp_config("fixture");
    let cwd = Path::new("/tmp/project");
    let mut options = parsed_options();
    options.session_options.as_mut().unwrap().allowed_tools =
        Some(vec!["read_file".into(), "write_file".into()]);
    let key = acp_client_cache_key("fixture", &config, cwd, &options);
    options.session_options.as_mut().unwrap().allowed_tools =
        Some(vec!["write_file".into(), "read_file".into()]);
    assert_eq!(key, acp_client_cache_key("fixture", &config, cwd, &options));
    options.session_options.as_mut().unwrap().allowed_tools = Some(vec!["read_file".into()]);
    assert_ne!(key, acp_client_cache_key("fixture", &config, cwd, &options));
}

#[test]
fn agent_acp_defaults_reach_new_session_and_prompt_openclaw_projection() {
    use agent_client_protocol::{EnvVariable, McpServer, McpServerStdio};
    use vw_api_acp_model::acp_model_source::AcpModelSource::{CliLocal, SessionModel};

    let project = super::super::model_source::drivers::openclaw::project_mcp;
    let server = McpServerStdio::new("ruejs_graph_probe", "/private/tools/rustcodegraph")
        .args(vec!["serve".into(), "--mcp".into()]);
    let mut options = parsed_options();
    options.session_options = None;
    options.mcp_servers = vec![McpServer::Stdio(server.clone())];
    assert!(project(&options, SessionModel).is_err());

    options.full_access = true;
    options.permission_mode = Some(PermissionMode::ApproveAll);
    assert!(project(&options, SessionModel).is_err());
    options.non_interactive_permissions = None;
    assert!(project(&options, CliLocal).is_err());
    options.permission_mode = Some(PermissionMode::DenyAll);
    assert!(project(&options, SessionModel).is_err());
    options.permission_mode = Some(PermissionMode::ApproveReads);
    assert!(project(&options, SessionModel).is_err());
    options.permission_mode = Some(PermissionMode::ApproveAll);
    options.session_options = parsed_options().session_options;

    let projected = project(&options, SessionModel).unwrap();
    assert_eq!(
        projected["ruejs_graph_probe"],
        serde_json::json!({"transport":"stdio","command":"/private/tools/rustcodegraph","args":["serve","--mcp"]})
    );

    options.mcp_servers = vec![McpServer::Stdio(
        server.clone().env(vec![EnvVariable::new("TOKEN", "fixture")]),
    )];
    assert!(project(&options, SessionModel).is_err());
    options.mcp_servers = vec![McpServer::Stdio(server.args(vec!["${VW_OPENCLAW_RELAY_TOKEN}".into()]))];
    assert!(project(&options, SessionModel).is_err());

    options.mcp_servers.clear();
    assert!(project(&options, SessionModel).unwrap().is_empty());
}

#[test]
fn claude_session_modes_partition_the_client_cache() {
    let cfg = acp_config("claude-agent-acp");
    let key = |options: &ParsedAcpOptions| {
        acp_client_cache_key("claude", &cfg, Path::new("/project"), options)
    };
    let mut options = parsed_options();
    let inherited = key(&options);
    options.claude_settings.fast_mode = Some(false);
    let standard = key(&options);
    assert_ne!(inherited, standard);
    options.claude_settings.fast_mode = Some(true);
    let fast = key(&options);
    assert_ne!(standard, fast);
    options.claude_settings.ultracode = Some(true);
    assert_ne!(fast, key(&options));
}
