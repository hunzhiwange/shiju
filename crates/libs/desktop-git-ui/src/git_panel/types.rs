#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConventionalCommitType {
    Feat,
    Fix,
    Docs,
    Style,
    Refactor,
    Perf,
    Test,
    Build,
    Ci,
    Chore,
    Revert,
    Init,
    Config,
    Release,
    Deploy,
    Merge,
    Wip,
    Typo,
    Locale,
}

impl ConventionalCommitType {
    pub const fn all() -> [ConventionalCommitType; 19] {
        [
            ConventionalCommitType::Feat,
            ConventionalCommitType::Fix,
            ConventionalCommitType::Docs,
            ConventionalCommitType::Style,
            ConventionalCommitType::Refactor,
            ConventionalCommitType::Perf,
            ConventionalCommitType::Test,
            ConventionalCommitType::Build,
            ConventionalCommitType::Ci,
            ConventionalCommitType::Chore,
            ConventionalCommitType::Revert,
            ConventionalCommitType::Init,
            ConventionalCommitType::Config,
            ConventionalCommitType::Release,
            ConventionalCommitType::Deploy,
            ConventionalCommitType::Merge,
            ConventionalCommitType::Wip,
            ConventionalCommitType::Typo,
            ConventionalCommitType::Locale,
        ]
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            ConventionalCommitType::Feat => "feat",
            ConventionalCommitType::Fix => "fix",
            ConventionalCommitType::Docs => "docs",
            ConventionalCommitType::Style => "style",
            ConventionalCommitType::Refactor => "refactor",
            ConventionalCommitType::Perf => "perf",
            ConventionalCommitType::Test => "test",
            ConventionalCommitType::Build => "build",
            ConventionalCommitType::Ci => "ci",
            ConventionalCommitType::Chore => "chore",
            ConventionalCommitType::Revert => "revert",
            ConventionalCommitType::Init => "init",
            ConventionalCommitType::Config => "config",
            ConventionalCommitType::Release => "release",
            ConventionalCommitType::Deploy => "deploy",
            ConventionalCommitType::Merge => "merge",
            ConventionalCommitType::Wip => "wip",
            ConventionalCommitType::Typo => "typo",
            ConventionalCommitType::Locale => "locale",
        }
    }

    #[allow(dead_code)]
    pub fn from_prefix(s: &str) -> Option<ConventionalCommitType> {
        match s {
            "feat" => Some(ConventionalCommitType::Feat),
            "fix" => Some(ConventionalCommitType::Fix),
            "docs" => Some(ConventionalCommitType::Docs),
            "style" => Some(ConventionalCommitType::Style),
            "refactor" => Some(ConventionalCommitType::Refactor),
            "perf" => Some(ConventionalCommitType::Perf),
            "test" => Some(ConventionalCommitType::Test),
            "build" => Some(ConventionalCommitType::Build),
            "ci" => Some(ConventionalCommitType::Ci),
            "chore" => Some(ConventionalCommitType::Chore),
            "revert" => Some(ConventionalCommitType::Revert),
            "init" => Some(ConventionalCommitType::Init),
            "config" => Some(ConventionalCommitType::Config),
            "release" => Some(ConventionalCommitType::Release),
            "deploy" => Some(ConventionalCommitType::Deploy),
            "merge" => Some(ConventionalCommitType::Merge),
            "wip" => Some(ConventionalCommitType::Wip),
            "typo" => Some(ConventionalCommitType::Typo),
            "locale" => Some(ConventionalCommitType::Locale),
            _ => None,
        }
    }
}

impl std::fmt::Display for ConventionalCommitType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitWorktreeOption {
    pub directory: String,
    pub label: String,
    pub branch: Option<String>,
}

impl std::fmt::Display for GitWorktreeOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}
