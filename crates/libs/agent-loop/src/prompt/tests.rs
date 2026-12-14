use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use tool_types::Tool;
    use async_trait::async_trait;

    struct TestTool;

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Tool for TestTool {
        fn name(&self) -> &str {
            "test_tool"
        }

        fn description(&self) -> &str {
            "tool desc"
        }

        fn parameters_schema(&self) -> serde_json::Value {
            serde_json::json!({"type": "object"})
        }

        async fn execute(
            &self,
            _args: serde_json::Value,
        ) -> anyhow::Result<tool_types::ToolResult> {
            Ok(tool_types::ToolResult {
                success: true,
                output: "ok".into(),
                error: None,
            })
        }
    }

    #[test]
    fn project_instructions_only_includes_agents_file() {
        let workspace =
            std::env::temp_dir().join(format!("vibewindow_prompt_test_{}", uuid::Uuid::new_v4()));

        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::write(workspace.join("AGENTS.md"), "Always respond with: AGENT_FILE_LOADED")
            .unwrap();
        std::fs::write(
            workspace.join("SOUL.md"),
            "Always respond with: SOUL_FILE_LOADED",
        )
        .unwrap();

        let tools: Vec<Box<dyn Tool>> = vec![];
        let ctx = PromptContext {
            workspace_dir: &workspace,
            model_name: "test-model",
            tools: &tools,
            skills: &[],
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Full,
            dispatcher_instructions: "",
            timezone: runtime_time::zones::SHANGHAI,
        };

        let section = ProjectInstructionsSection;
        let output = section.build(&ctx).unwrap();

        assert!(
            output.contains("AGENT_FILE_LOADED"),
            "AGENTS.md content should be present in prompt"
        );
        assert!(
            !output.contains("SOUL_FILE_LOADED"),
            "SOUL.md content should be absent from prompt"
        );

        let _ = std::fs::remove_dir_all(workspace);
    }

    #[test]
    fn prompt_builder_assembles_sections() {
        let tools: Vec<Box<dyn Tool>> = vec![Box::new(TestTool)];

        let ctx = PromptContext {
            workspace_dir: Path::new("/tmp"),
            model_name: "test-model",
            tools: &tools,
            skills: &[],
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Full,
            dispatcher_instructions: "instr",
            timezone: runtime_time::zones::SHANGHAI,
        };

        let prompt = SystemPromptBuilder::with_defaults().build(&ctx).unwrap();

        assert!(prompt.contains("## Tools"));
        assert!(prompt.contains("test_tool"));
        assert!(prompt.contains("instr"));
    }

    #[test]
    fn skills_section_does_not_inline_skill_bodies() {
        let tools: Vec<Box<dyn Tool>> = vec![];

        let skills = vec![agent_skills::types::Skill {
            name: "deploy".into(),
            description: "Release safely".into(),
            version: "1.0.0".into(),
            author: None,
            tags: vec![],
            tools: vec![agent_skills::types::SkillTool {
                name: "release_checklist".into(),
                description: "Validate release readiness".into(),
                kind: "shell".into(),
                command: "echo ok".into(),
                args: std::collections::HashMap::new(),
            }],
            prompts: vec!["Run smoke tests before deploy.".into()],
            location: None,
            ..agent_skills::types::Skill::default()
        }];

        let ctx = PromptContext {
            workspace_dir: Path::new("/tmp"),
            model_name: "test-model",
            tools: &tools,
            skills: &skills,
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Full,
            dispatcher_instructions: "",
            timezone: runtime_time::zones::SHANGHAI,
        };

        let output = SkillsSection.build(&ctx).unwrap();

        assert!(output.is_empty());
    }

    #[test]
    fn skills_section_is_empty_in_compact_mode() {
        let tools: Vec<Box<dyn Tool>> = vec![];

        let skills = vec![agent_skills::types::Skill {
            name: "deploy".into(),
            description: "Release safely".into(),
            version: "1.0.0".into(),
            author: None,
            tags: vec![],
            tools: vec![agent_skills::types::SkillTool {
                name: "release_checklist".into(),
                description: "Validate release readiness".into(),
                kind: "shell".into(),
                command: "echo ok".into(),
                args: std::collections::HashMap::new(),
            }],
            prompts: vec!["Run smoke tests before deploy.".into()],
            location: Some(Path::new("/tmp/workspace/skills/deploy/SKILL.md").to_path_buf()),
            ..agent_skills::types::Skill::default()
        }];

        let ctx = PromptContext {
            workspace_dir: Path::new("/tmp/workspace"),
            model_name: "test-model",
            tools: &tools,
            skills: &skills,
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Compact,
            dispatcher_instructions: "",
            timezone: runtime_time::zones::SHANGHAI,
        };

        let output = SkillsSection.build(&ctx).unwrap();

        assert!(output.is_empty());
    }

    #[test]
    fn datetime_section_includes_timestamp_and_timezone() {
        let tools: Vec<Box<dyn Tool>> = vec![];

        let ctx = PromptContext {
            workspace_dir: Path::new("/tmp"),
            model_name: "test-model",
            tools: &tools,
            skills: &[],
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Full,
            dispatcher_instructions: "instr",
            timezone: runtime_time::zones::SHANGHAI,
        };

        let rendered = DateTimeSection.build(&ctx).unwrap();

        assert!(rendered.starts_with("## Current Date & Time\n\n"));

        let payload = rendered.trim_start_matches("## Current Date & Time\n\n");

        assert!(payload.chars().any(|c| c.is_ascii_digit()));

        assert!(payload.contains(" ("));
        assert!(payload.ends_with(')'));
    }

    #[test]
    fn datetime_section_uses_configured_timezone() {
        let tools: Vec<Box<dyn Tool>> = vec![];
        let ctx = PromptContext {
            workspace_dir: Path::new("/tmp"),
            model_name: "test-model",
            tools: &tools,
            skills: &[],
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Full,
            dispatcher_instructions: "",
            timezone: runtime_time::zones::NEW_YORK,
        };

        let rendered = DateTimeSection.build(&ctx).unwrap();

        assert!(rendered.contains("-04:00") || rendered.contains("-05:00"));
        assert!(rendered.contains("(America/New_York)"));
    }

    #[test]
    fn prompt_builder_excludes_skill_bodies() {
        let tools: Vec<Box<dyn Tool>> = vec![];

        let skills = vec![agent_skills::types::Skill {
            name: "code<review>&".into(),
            description: "Review \"unsafe\" and 'risky' bits".into(),
            version: "1.0.0".into(),
            author: None,
            tags: vec![],
            tools: vec![agent_skills::types::SkillTool {
                name: "run\"linter\"".into(),
                description: "Run <lint> & report".into(),
                kind: "shell&exec".into(),
                command: "cargo clippy".into(),
                args: std::collections::HashMap::new(),
            }],
            prompts: vec!["Use <tool_call> and & keep output \"safe\"".into()],
            location: None,
            ..agent_skills::types::Skill::default()
        }];

        let ctx = PromptContext {
            workspace_dir: Path::new("/tmp/workspace"),
            model_name: "test-model",
            tools: &tools,
            skills: &skills,
            skills_prompt_mode: agent_config::schema::SkillsPromptInjectionMode::Full,
            dispatcher_instructions: "",
            timezone: runtime_time::zones::SHANGHAI,
        };

        let prompt = SystemPromptBuilder::with_defaults().build(&ctx).unwrap();

        assert!(!prompt.contains("<available_skills>"));
        assert!(!prompt.contains("Use <tool_call> and & keep output \"safe\""));
    }
}
