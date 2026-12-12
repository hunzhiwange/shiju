use std::collections::BTreeMap;

pub const SKILL_DOWNLOAD_POLICY_FILE: &str = ".download-policy.toml";

pub const SKILLS_SH_HOST: &str = "skills.sh";

pub const DEFAULT_PRELOADED_SKILL_SOURCES: [(&str, &str); 3] = [
    ("create-task-plans", "bundled:create-task-plans"),
    ("do-task-plans", "bundled:do-task-plans"),
    ("rustcodegraph", "bundled:rustcodegraph"),
];

pub struct BuiltinPreloadedSkill {
    pub dir_name: &'static str,
    pub source_url: &'static str,
    pub markdown: &'static str,
}

pub const BUILTIN_PRELOADED_SKILLS: [BuiltinPreloadedSkill; 3] = [
    BuiltinPreloadedSkill {
        dir_name: "create-task-plans",
        source_url: "bundled:create-task-plans",
        markdown: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../skills/create-task-plan-skills/create-task-plans/SKILL.md"
        )),
    },
    BuiltinPreloadedSkill {
        dir_name: "do-task-plans",
        source_url: "bundled:do-task-plans",
        markdown: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../skills/create-task-plan-skills/do-task-plans/SKILL.md"
        )),
    },
    BuiltinPreloadedSkill {
        dir_name: "rustcodegraph",
        source_url: "bundled:rustcodegraph",
        markdown: include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../skills/create-task-plan-skills/rustcodegraph/SKILL.md"
        )),
    },
];

pub fn default_policy_version() -> u32 {
    1
}

pub fn default_preloaded_skill_aliases() -> BTreeMap<String, String> {
    DEFAULT_PRELOADED_SKILL_SOURCES
        .iter()
        .map(|(alias, source)| ((*alias).to_string(), (*source).to_string()))
        .collect()
}

pub fn default_version() -> String {
    "0.1.0".to_string()
}
#[cfg(test)]
#[path = "constants_tests.rs"]
mod constants_tests;
