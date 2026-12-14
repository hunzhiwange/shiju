use crate::{Skill, SkillTool};
use crate::prompt::{skills_to_prompt, skills_to_prompt_with_mode};
use std::path::Path;
use std::collections::HashMap;
use std::path::PathBuf;

#[test]
fn skills_to_prompt_empty() {
    let prompt = skills_to_prompt(&[], Path::new("/tmp"));
    assert!(prompt.is_empty());
}

#[test]
fn skills_to_prompt_with_skills() {
    let skills = vec![Skill {
        name: "test".to_string(),
        description: "A test".to_string(),
        version: "1.0.0".to_string(),
        author: None,
        tags: vec![],
        tools: vec![],
        prompts: vec!["Do the thing.".to_string()],
        location: None,
        ..Skill::default()
    }];
    let prompt = skills_to_prompt(&skills, Path::new("/tmp"));

    assert!(prompt.contains("<available_skills>"));
    assert!(prompt.contains("<name>test</name>"));
    assert!(prompt.contains("<instruction>Do the thing.</instruction>"));
}

#[test]
fn skills_to_prompt_compact_mode_omits_instructions_and_tools() {
    let skills = vec![Skill {
        name: "test".to_string(),
        description: "A test".to_string(),
        version: "1.0.0".to_string(),
        author: None,
        tags: vec![],
        tools: vec![SkillTool {
            name: "run".to_string(),
            description: "Run task".to_string(),
            kind: "shell".to_string(),
            command: "echo hi".to_string(),
            args: HashMap::new(),
        }],
        prompts: vec!["Do the thing.".to_string()],
        location: Some(PathBuf::from("/tmp/workspace/skills/test/SKILL.md")),
        ..Skill::default()
    }];

    let prompt = skills_to_prompt_with_mode(
        &skills,
        Path::new("/tmp/workspace"),
        config_skills::SkillsPromptInjectionMode::Compact,
    );

    assert!(prompt.contains("<available_skills>"));
    assert!(prompt.contains("<name>test</name>"));
    assert!(prompt.contains("<location>skills/test/SKILL.md</location>"));
    assert!(prompt.contains(
        "Before taking task actions for a skill that applies or is invoked, read its complete instruction file from `location`."
    ));

    assert!(!prompt.contains("<instructions>"));
    assert!(!prompt.contains("<instruction>Do the thing.</instruction>"));
    assert!(!prompt.contains("<tools>"));
}

#[test]
fn skills_to_prompt_includes_tools() {
    let skills = vec![Skill {
        name: "weather".to_string(),
        description: "Get weather".to_string(),
        version: "1.0.0".to_string(),
        author: None,
        tags: vec![],
        tools: vec![SkillTool {
            name: "get_weather".to_string(),
            description: "Fetch forecast".to_string(),
            kind: "shell".to_string(),
            command: "curl wttr.in".to_string(),
            args: HashMap::new(),
        }],
        prompts: vec![],
        location: None,
        ..Skill::default()
    }];
    let prompt = skills_to_prompt(&skills, Path::new("/tmp"));

    assert!(prompt.contains("weather"));
    assert!(prompt.contains("<name>get_weather</name>"));
    assert!(prompt.contains("<description>Fetch forecast</description>"));
    assert!(prompt.contains("<kind>shell</kind>"));
}

#[test]
fn skills_to_prompt_escapes_xml_content() {
    let skills = vec![Skill {
        name: "xml<skill>".to_string(),
        description: "A & B".to_string(),
        version: "1.0.0".to_string(),
        author: None,
        tags: vec![],
        tools: vec![],
        prompts: vec!["Use <tool> & check \"quotes\".".to_string()],
        location: None,
        ..Skill::default()
    }];

    let prompt = skills_to_prompt(&skills, Path::new("/tmp"));

    assert!(prompt.contains("<name>xml&lt;skill&gt;</name>"));
    assert!(prompt.contains("<description>A &amp; B</description>"));
    assert!(
        prompt.contains(
            "<instruction>Use &lt;tool&gt; &amp; check &quot;quotes&quot;.</instruction>"
        )
    );
}
