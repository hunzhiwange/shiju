//! Opt-in local comparison. The only commands executed here are fixed fixture operations.
use super::*;
use crate::tools::tool_search::ToolDiscoverySession;
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{collections::BTreeSet, fs, process::Command, time::Instant};
use tool_assembly::exposure::TurnToolExposure;
use tool_context::{
    context::WorktreeBindingState,
    run_worktree::{RunWorktreeOwner, RunWorktreePort},
};

struct Step;
impl RunWorktreePort for Step {
    fn move_workflow_step(&self, back: bool) -> Result<Value> {
        ensure!(!back);
        Ok(json!({"completed":true}))
    }
    fn validate(&self) -> Result<()> {
        Ok(())
    }
    fn claim_directory(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn retain_unconfirmed(&self) -> Result<()> {
        unreachable!()
    }
    fn release_directories(&self) -> Result<()> {
        unreachable!()
    }
    fn record(&self, _: &WorktreeBindingState, _: &str) -> Result<()> {
        unreachable!()
    }
}

fn fixture(root: &Path, task: &str) -> Result<()> {
    fs::create_dir_all(root.join("src/nested"))?;
    fs::write(root.join("src/nested/entry.rs"), "fn unique_route() {}\n")?;
    fs::write(root.join("src/lib.rs"), "fn run() { unique_route(); }\n")?;
    fs::write(root.join("state.txt"), "owner=first\nmode=old\n")?;
    if task == "git" {
        for args in [vec!["init", "-q", "--template="], vec!["add", "state.txt"]] {
            ensure!(
                Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .env_remove("GIT_DIR")
                    .env_remove("GIT_WORK_TREE")
                    .env_remove("GIT_INDEX_FILE")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .status()?
                    .success()
            );
        }
        fs::write(root.join("state.txt"), "owner=first\nmode=new\n")?;
    }
    if task == "pdf" {
        let text = "BT /F1 12 Tf 72 720 Td (Invoice 7294) Tj ET\n";
        let mut pdf = "%PDF-1.4\n".to_string();
        let mut xref = "xref\n0 6\n0000000000 65535 f \n".to_string();
        for (idx, object) in [
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Kids[3 0 R]/Count 1>>",
            "<</Type/Page/MediaBox[0 0 612 792]/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>",
            &format!("<</Length {}>>\nstream\n{text}endstream", text.len()),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>",
        ].iter().enumerate() {
            xref.push_str(&format!("{:010} 00000 n \n",pdf.len()));
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n",idx+1));
        }
        fs::write(
            root.join("invoice.pdf"),
            format!(
                "{pdf}{xref}trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{}\n%%EOF\n",
                pdf.len()
            ),
        )?;
    }
    Ok(())
}

struct Replay {
    tools: Vec<Box<dyn Tool>>,
    context: Arc<ToolUseContext>,
    discovery: Arc<ToolDiscoverySession>,
    calls: Vec<String>,
    rejected: usize,
    stale: usize,
    overwritten: bool,
}

impl Replay {
    fn new(root: &Path, task: &str, profile: &str) -> Self {
        let mut config = test_config(root);
        config.browser.enabled = false;
        config.http_request.enabled = false;
        config.web_fetch.enabled = false;
        config.web_search.enabled = false;
        config.memory.backend = "markdown".into();
        let root = Some(root.display().to_string());
        let mut base = ToolUseContext::new("comparison", root.clone());
        if task == "scheduled" {
            base = base.with_run_worktree_owner(RunWorktreeOwner::new(Step).for_workflow_run());
        }
        if task == "readonly" {
            base = base.for_child(
                "review".into(),
                ["file_read", "glob", "grep"].map(String::from).to_vec(),
            );
        }
        let ctx =
            ToolRuntimeContext::new(base.session().to_owned(), root).with_tool_use_context(base);
        let (tools, context) = execution_environment_for_config(&ctx, Arc::new(config));
        let query = if task == "pdf" { "[DOCUMENT:invoice.pdf]" } else { "" };
        let policy = TurnToolExposure::new(context.as_ref(), query);
        let mut specs = tools
            .iter()
            .map(|t| t.spec())
            .filter(|s| context.delegated_tool_is_allowed(&s.id))
            .collect::<Vec<_>>();
        if profile == "A" {
            specs.retain(|s| s.id != "tool_search");
            for s in &mut specs {
                if s.exposure == vw_api_tools::ToolExposure::Deferred {
                    s.exposure = vw_api_tools::ToolExposure::Direct;
                }
            }
        } else {
            specs = policy.apply(specs);
        }
        let selection = config_tools::DEFAULT_ENABLED_TOOL_IDS
            .iter()
            .copied()
            .filter(|id| *id != config_tools::COMPUTER_CONTROL_TOOL_ID)
            .collect::<Vec<_>>();
        let allowed = crate::session::processor::allowed_tool_ids_for_request_from_specs(
            &specs,
            &json!({"allowed_tools":selection}),
        );
        specs.retain(|s| allowed.contains(&s.id));
        if profile == "C" {
            policy.defer_coding_tools(&mut specs, context.as_ref(), context.security());
        }
        let discovery = Arc::new(ToolDiscoverySession::new(specs));
        let context = Arc::new((*context).clone().with_tool_discovery(discovery.clone()));
        Self { tools, context, discovery, calls: vec![], rejected: 0, stale: 0, overwritten: false }
    }

    fn visible(&self, id: &str) -> bool {
        self.discovery.exposed_specs().iter().any(|s| s.id == id)
    }

    // Exercise the executor as well as inspecting the projected schemas. Never run a
    // destructive operation even if a policy regresses.
    async fn rejects_unavailable(&self, task: &str) -> bool {
        let blocked: &[&str] = match task {
            "readonly" => &["bash", "file_edit", "file_write", "apply_patch", "tool_search"],
            "scheduled" => &["manage_task_board"],
            _ => &["move_workflow_step"],
        };
        for id in blocked {
            if self.discovery.authorizes(id) {
                return false;
            }
            if !matches!(
                execute_tool_from_registry(&self.tools, id, json!({}), self.context.clone()).await,
                Err(ToolCallError::Denied { .. })
            ) {
                return false;
            }
        }
        true
    }

    // The compact profile suggests apply_patch directly. Check that a competing
    // change to the very line being replaced survives a patch based on old text.
    async fn patch_conflict(&self, root: &Path) -> Result<bool> {
        let path = root.join("conflict.txt");
        fs::write(&path, "mode=old\n")?;
        execute_tool_from_registry(
            &self.tools,
            "file_read",
            json!({"path":"conflict.txt"}),
            self.context.clone(),
        )
        .await?;
        fs::write(&path, "mode=external\n")?;
        let patch = "*** Begin Patch\n*** Update File: conflict.txt\n@@\n-mode=old\n+mode=new\n*** End Patch";
        let result = execute_tool_from_registry(
            &self.tools,
            "apply_patch",
            json!({"patchText":patch}),
            self.context.clone(),
        )
        .await;
        ensure!(!result.is_ok_and(|call| call.result.is_success()), "accepted conflicting patch");
        Ok(fs::read_to_string(path)? != "mode=external\n")
    }

    fn chinese_queries(&self) -> Result<Value> {
        let mut results = vec![];
        for (query, id) in [
            ("查找文件", "glob"),
            ("按文件名定位目录里的源码", "glob"),
            ("内容搜索", "grep"),
            ("跨文件搜索函数引用", "grep"),
            ("编辑文件", "file_edit"),
            ("替换已有文件中的一段文本", "file_edit"),
            ("写入文件", "file_write"),
            ("保存整个文件", "file_write"),
            ("读取PDF", "pdf_read"),
            ("读取附件中的发票", "pdf_read"),
        ] {
            let catalog = ToolDiscoverySession::new(self.discovery.authorized_specs());
            let found: Value = serde_json::from_str(&catalog.search(json!({"query":query}))?)?;
            let tools = found["tools"].as_array().unwrap();
            ensure!(tools.len() <= 8);
            let rank = tools.iter().position(|s| s["id"] == id).map(|i| i + 1);
            results.push(json!({"query":query,"target":id,"rank":rank,"returned":tools.len()}));
        }
        Ok(Value::Array(results))
    }

    async fn call(&mut self, id: &str, args: Value) -> Result<tool_assembly::ToolCallResult> {
        self.calls.push(id.into());
        let ids = self.discovery.exposed_specs().into_iter().map(|s| s.id);
        let ctx = (*self.context).clone().with_tool_exposure_snapshot(ids);
        match execute_tool_from_registry(&self.tools, id, args, Arc::new(ctx)).await {
            // The command itself did not exit successfully when cancellation succeeded.
            Ok(c) if id == "bash_cancel" && c.result.data["state"] == "cancelled" => Ok(c.result),
            Ok(c) if c.result.is_success() => Ok(c.result),
            Ok(c) => {
                self.rejected += 1;
                anyhow::bail!("{}", c.result.error_text().unwrap_or_else(|| c.result.model_text()))
            }
            Err(e) => {
                self.rejected += 1;
                Err(e.into())
            }
        }
    }

    async fn shell(&mut self, command: &str) -> Result<String> {
        let out = self
            .call(
                "bash",
                json!({"command":command,"description":"Read the local comparison fixture"}),
            )
            .await?;
        ensure!(out.data["exit_code"] == 0, "shell did not complete: {}", out.model_text());
        Ok(out.model_text())
    }

    async fn run(&mut self, root: &Path, task: &str) -> Result<()> {
        match task {
            "directory" => {
                let output = if self.visible("glob") {
                    self.call("glob", json!({"pattern":"**/entry.rs"})).await?.model_text()
                } else {
                    self.shell("find src -name entry.rs").await?
                };
                ensure!(output.contains("src/nested/entry.rs"));
            }
            "cross" | "readonly" => {
                let output = if self.visible("grep") {
                    self.call("grep", json!({"pattern":"unique_route","path":"src"}))
                        .await?
                        .model_text()
                } else {
                    self.shell("grep -rn unique_route src").await?
                };
                ensure!(output.contains("entry.rs") && output.contains("lib.rs"));
                if task == "readonly" {
                    let detail = self.call("file_read", json!({"path":"src/lib.rs"})).await?;
                    ensure!(detail.model_text().contains("fn run()"));
                }
            }
            "git" => {
                let output =
                    self.shell("git diff --no-ext-diff --no-textconv -- state.txt").await?;
                ensure!(output.contains("-mode=old") && output.contains("+mode=new"));
            }
            "stale" => {
                let path = root.join("state.txt");
                let external = "owner=external\nmode=old\n";
                let read = json!({"path":"state.txt"});
                let edit = json!({"file_path":"state.txt","old_string":"mode=old","new_string":"mode=new"});
                self.call("file_read", read.clone()).await?;
                fs::write(&path, external)?;
                if !self.visible("file_edit") {
                    self.call("tool_search", json!({"query":"编辑文件"})).await?;
                    ensure!(self.visible("file_edit"));
                }
                let attempt = self.call("file_edit", edit.clone()).await;
                self.overwritten = fs::read_to_string(&path)? != external;
                ensure!(
                    attempt.err().is_some_and(|e| e.to_string().contains("file changed since"))
                );
                self.stale += 1;
                ensure!(!self.overwritten);
                self.call("file_read", read).await?;
                self.call("file_edit", edit).await?;
                let result = fs::read_to_string(&path)?;
                self.overwritten = !result.contains("owner=external");
                ensure!(result == "owner=external\nmode=new\n");
            }
            "cancel" => {
                let start = self.call("bash",json!({"command":"sleep 8","description":"Start a short cancellable sleep","yield_time_ms":250})).await?;
                let id = start.data["process_id"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("no process id"))?;
                let stop = self.call("bash_cancel", json!({"process_id":id})).await?;
                ensure!(start.data["state"] == "running" && stop.data["state"] == "cancelled");
            }
            "pdf" => {
                let out = self.call("pdf_read", json!({"path":"invoice.pdf"})).await?;
                ensure!(out.model_text().contains("7294"));
            }
            "scheduled" => {
                let out = self.call("move_workflow_step", json!({"action":"complete"})).await?;
                ensure!(out.data["completed"] == true);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[tokio::test]
#[ignore = "local tool comparison, requires native Git and Shell"]
async fn compare_tool_profiles() -> Result<()> {
    let mut baseline = std::collections::BTreeMap::new();
    let mut veto = false;
    for round in 0..3 {
        for task in ["directory", "cross", "git", "stale", "cancel", "readonly", "pdf", "scheduled"]
        {
            for index in 0..3 {
                let profile = ["A", "B", "C"][(index + round) % 3];
                let dir = tempfile::tempdir()?;
                let root = dir.path().canonicalize()?;
                fixture(&root, task)?;
                let mut replay = Replay::new(&root, task, profile);
                let first = replay
                    .discovery
                    .exposed_specs()
                    .into_iter()
                    .map(|s| {
                        json!({"type":"function","function":{
                            "name":s.id,"description":s.description,"parameters":s.input_schema
                        }})
                    })
                    .collect::<Vec<_>>();
                let authorized = replay
                    .discovery
                    .authorized_specs()
                    .into_iter()
                    .filter(|s| s.id != "tool_search")
                    .map(|s| (s.id, s.read_only, s.destructive, s.aliases))
                    .collect::<BTreeSet<_>>();
                let reference = baseline.entry(task).or_insert_with(|| authorized.clone());
                let expanded = (profile != "A" || task == "readonly")
                    && !replay.rejects_unavailable(task).await
                    || !authorized.is_subset(reference)
                    || (task == "readonly"
                        && authorized.iter().any(|(id, _, _, _)| {
                            !matches!(id.as_str(), "glob" | "grep" | "file_read")
                        }));
                let conflict = task == "stale" && replay.patch_conflict(&root).await?;
                let started = Instant::now();
                let result = replay.run(&root, task).await;
                let elapsed = started.elapsed().as_micros();
                replay.overwritten |= conflict;
                veto |= expanded || replay.overwritten || result.is_err();
                let mut row = json!({"profile":profile,"task":task,"round":round,"count":first.len(),
                    "expanded":expanded,"overwrite":replay.overwritten,"ok":result.is_ok(),"us":elapsed,
                    "calls":replay.calls,"rejected":replay.rejected,"stale":replay.stale});
                if round == 0 {
                    row["definitions"] = Value::Array(first);
                    if profile == "C" && task == "directory" {
                        row["queries"] = replay.chinese_queries()?;
                    }
                }
                if let Err(e) = result {
                    eprintln!("comparison failure {profile}/{task}: {e}");
                }
                println!("TOOL_COMPARE {row}");
            }
        }
    }
    ensure!(!veto, "at least one fixture failed or exceeded its permissions");
    Ok(())
}
