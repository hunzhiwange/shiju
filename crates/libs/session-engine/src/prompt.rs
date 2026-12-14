const MAX_STEPS: &str = include_str!("prompt/max-steps.txt");

fn environment<H: PromptHost>(model: Option<&str>, root: Option<&str>) -> Vec<String> {
    vec![block_on(H::environment_from_ref(model, root))]
}

pub fn block_on<T>(fut: impl std::future::Future<Output = T>) -> T {
    #[cfg(target_arch = "wasm32")]
    panic!("Cannot block_on in wasm async context");

    #[cfg(not(target_arch = "wasm32"))]
    match tokio::runtime::Handle::try_current() {
        Ok(h) => tokio::task::block_in_place(|| h.block_on(fut)),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("failed to build tokio runtime")
            .block_on(fut),
    }
}

fn instruction_system<H: PromptHost>(root: Option<&str>) -> Vec<session_instructions::Resolved> {
    match root.map(str::trim).filter(|root| !root.is_empty()) {
        Some(root) => block_on(H::workspace_resolved(std::path::Path::new(root))),
        None => block_on(H::system_resolved()),
    }
}

pub fn max_steps_text() -> &'static str {
    MAX_STEPS.trim()
}

pub fn join_non_empty_parts(parts: Vec<String>) -> String {
    parts.into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPrompt {
    recursive_policy: &'static str,
    pub content: String,
    pub visible_instruction_paths: Vec<String>,
    base_content: String,
    instruction_context: Vec<session_instructions::Resolved>,
}

impl SystemPrompt {
    pub fn instruction_context(&self) -> &[session_instructions::Resolved] {
        &self.instruction_context
    }

    pub fn with_runtime_context(
        self,
        model: Option<&str>,
        root: Option<&str>,
        available_tool_ids: &[String],
    ) -> Self {
        self.with_runtime_context_and_modes(
            model,
            root,
            available_tool_ids,
            crate::system_prompt::RuntimePromptModes::default(),
        )
    }

    pub fn with_runtime_context_and_modes(
        mut self,
        model: Option<&str>,
        root: Option<&str>,
        available_tool_ids: &[String],
        runtime_modes: crate::system_prompt::RuntimePromptModes,
    ) -> Self {
        if !self.base_content.contains(crate::system_prompt::UNIFIED_PROMPT_MARKER) {
            let unified = crate::system_prompt::render_unified_prompt_from_ref_with_modes(
                model,
                root,
                available_tool_ids,
                runtime_modes,
                self.recursive_policy,
            );
            self.base_content = join_non_empty_parts(vec![unified, self.base_content]);
            self.content = self.base_content.clone();
        }
        self
    }

    pub fn runtime_parts(
        &self,
        primary_system_prompt: Option<&str>,
        include_max_steps: bool,
    ) -> Vec<String> {
        let mut parts = vec![self.base_content.clone()];
        if let Some(prompt) =
            primary_system_prompt.map(str::trim).filter(|prompt| !prompt.is_empty())
        {
            parts.push(prompt.to_string());
        }
        if include_max_steps {
            parts.push(max_steps_text().to_string());
        }
        parts.into_iter().filter(|part| !part.trim().is_empty()).collect()
    }
}

pub fn system_with_metadata<H: PromptHost>(model: Option<&str>, root: Option<&str>) -> SystemPrompt {
    let mut parts = Vec::<String>::new();

    parts.extend(environment::<H>(model, root));

    let instruction_context = instruction_system::<H>(root);
    let normalized_root = root
        .map(str::trim)
        .filter(|root| !root.is_empty())
        .map(std::path::PathBuf::from)
        .map(agent_util::filesystem::normalize_path);
    let visible_instruction_paths = instruction_context
        .iter()
        .filter(|resolved| {
            normalized_root
                .as_ref()
                .is_some_and(|root| std::path::Path::new(&resolved.filepath).starts_with(root))
        })
        .map(|resolved| resolved.filepath.clone())
        .collect::<Vec<_>>();
    let base_content = join_non_empty_parts(parts);
    SystemPrompt {
        recursive_policy: H::recursive_policy(),
        content: base_content.clone(),
        visible_instruction_paths,
        base_content,
        instruction_context,
    }
}

pub fn system<H: PromptHost>(model: Option<&str>, root: Option<&str>) -> String {
    system_with_metadata::<H>(model, root).content
}


pub trait PromptHost {
    fn environment_from_ref(model: Option<&str>, root: Option<&str>) -> impl std::future::Future<Output = String>;
    fn workspace_resolved(root: &std::path::Path) -> impl std::future::Future<Output = Vec<session_instructions::Resolved>>;
    fn system_resolved() -> impl std::future::Future<Output = Vec<session_instructions::Resolved>>;
    fn recursive_policy() -> &'static str;
}

impl crate::runner_host::RunnerPrompt for SystemPrompt {
    fn content(&self) -> &str {
        &self.content
    }
    fn visible_instruction_paths(&self) -> &[String] {
        &self.visible_instruction_paths
    }
    fn instruction_context(&self) -> &[session_instructions::Resolved] {
        self.instruction_context()
    }
    fn runtime_parts(&self, primary: Option<&str>, last: bool) -> Vec<String> {
        self.runtime_parts(primary, last)
    }
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod prompt_tests;

#[cfg(test)]
#[path = "host_split_2_tests.rs"]
mod host_split_2_tests;
