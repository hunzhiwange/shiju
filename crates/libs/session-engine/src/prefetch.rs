use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use crate::session_memory::Session;
use permission_runtime::next as permission_next;
use agent_project as project;

pub trait PrefetchHost {
    type Context;
    type State;
    fn root(ctx: &Self::Context) -> Option<&str>;
    fn default_agent() -> impl Future<Output = Result<String, String>>;
    fn permission_rules(name: &str) -> impl Future<Output = Option<permission_next::Ruleset>>;
    fn is_binary(path: &Path) -> bool;
    fn resolve_full_path(ctx: &Self::Context, path: &str) -> PathBuf;
    fn run_read(session: &mut Session, input: &str, ctx: &Self::Context, state: &mut Self::State);
}

pub fn block_on<F: Future>(fut: F) -> F::Output {
    #[cfg(target_arch = "wasm32")]
    panic!("block_on not supported on WASM");

    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            return tokio::task::block_in_place(|| handle.block_on(fut));
        }
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("创建 tokio 运行时")
            .block_on(fut)
    }
}

pub fn prefetch_allowed<H: PrefetchHost>(permission: &str, target: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    return false;

    #[cfg(not(target_arch = "wasm32"))]
    {
        let agent_name = block_on(H::default_agent()).unwrap_or_else(|_| "main".to_string());
        let ruleset = block_on(H::permission_rules(&agent_name))
            .or_else(|| block_on(H::permission_rules("main")))
            .unwrap_or_default();

        permission_next::evaluate(permission, target, &[ruleset]).action
            == permission_next::Action::Allow
    }
}

pub async fn app_session_scope_from_root_async(root: Option<&str>) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return None;

    #[cfg(not(target_arch = "wasm32"))]
    {
        let root = root.map(str::trim).filter(|s| !s.is_empty())?;

        let root_path = PathBuf::from(root);
        if !root_path.is_dir() {
            return None;
        }

        let tenant = project::default_tenant_scope();
        project::from_directory(&tenant, &root_path).await.ok().map(|(info, _)| info.id)
    }
}

pub fn app_session_scope_from_root(root: Option<&str>) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return None;

    #[cfg(not(target_arch = "wasm32"))]
    {
        block_on(app_session_scope_from_root_async(root))
    }
}

pub fn prefetch_seed_context<H: PrefetchHost>(
    session: &mut Session,
    query: &str,
    ctx: &H::Context,
    allowed_tools: &HashSet<String>,
    tool_state: &mut H::State,
) {
    let lines: Vec<&str> = query.lines().collect();

    if lines
        .iter()
        .enumerate()
        .any(|(i, _)| crate::tool_parsing::parse_tool_at(&lines, i, allowed_tools).is_some())
    {
        return;
    }

    let mut candidates: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if query.to_lowercase().contains("style.css")
        && seen.insert("style.css".to_string()) {
            candidates.push("style.css".to_string());
        }

    let re = regex::Regex::new(
        r#"(?i)(/[^ \t\r\n"'<>]+?\.[a-z0-9]{1,8}|[A-Za-z0-9_./-]{3,}?\.[A-Za-z0-9]{1,8})"#,
    )
    .unwrap();

    for cap in re.captures_iter(query) {
        if let Some(m) = cap.get(1) {
            let s = m.as_str().trim();

            if s.starts_with("http://") || s.starts_with("https://") {
                continue;
            }

            if seen.insert(s.to_string()) {
                candidates.push(s.to_string());
            }
        }

        if candidates.len() >= 3 {
            break;
        }
    }

    for p in candidates {
        let _ = try_prefetch_read::<H>(session, &p, ctx, tool_state);
    }
}

pub fn try_prefetch_read<H: PrefetchHost>(
    session: &mut Session,
    p: &str,
    ctx: &H::Context,
    tool_state: &mut H::State,
) -> bool {
    let full = H::resolve_full_path(ctx, p);

    if !full.exists() || !full.is_file() {
        return false;
    }

    if !prefetch_allowed::<H>("read", &full.to_string_lossy()) {
        return false;
    }

    if H::is_binary(&full) {
        return false;
    }

    let rel = H::root(ctx)
        .and_then(|root| full.strip_prefix(root).ok())
        .map(|pp| pp.to_string_lossy().to_string().replace('\\', "/"))
        .unwrap_or_else(|| p.to_string());

    let input = serde_json::json!({
        "filePath": rel,
        "offset": 0,
        "limit": 200,
        "output_mode": "content"
    })
    .to_string();

    H::run_read(session, &input, ctx, tool_state);

    true
}
