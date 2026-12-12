use glob::Pattern;
use std::path::MAIN_SEPARATOR;
use std::sync::LazyLock;

#[cfg(test)]
#[path = "ignore_tests.rs"]
mod ignore_tests;

static FOLDERS: LazyLock<std::collections::HashSet<&'static str>> = LazyLock::new(|| {
    [
        "node_modules",
        "bower_components",
        ".pnpm-store",
        "vendor",
        ".npm",
        "dist",
        "build",
        "out",
        ".next",
        "target",
        "bin",
        "obj",
        ".git",
        ".svn",
        ".hg",
        ".vscode",
        ".idea",
        ".turbo",
        ".output",
        "desktop",
        ".sst",
        ".cache",
        ".webkit-cache",
        "__pycache__",
        ".pytest_cache",
        "mypy_cache",
        ".history",
        ".gradle",
    ]
    .into_iter()
    .collect()
});

static FILES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    vec![
        "**/*.swp",
        "**/*.swo",
        "**/*.pyc",
        "**/.DS_Store",
        "**/Thumbs.db",
        "**/logs/**",
        "**/tmp/**",
        "**/temp/**",
        "**/*.log",
        "**/coverage/**",
        "**/.nyc_output/**",
    ]
});

static FILE_GLOBS: LazyLock<Vec<Pattern>> =
    LazyLock::new(|| FILES.iter().filter_map(|p| Pattern::new(p).ok()).collect());

pub static PATTERNS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut out = Vec::new();
    out.extend(FILES.iter().map(|s| s.to_string()));
    out.extend(FOLDERS.iter().map(|s| s.to_string()));
    out
});

fn split_path(path: &str) -> impl Iterator<Item = &str> {
    path.split(MAIN_SEPARATOR).flat_map(|p| p.split('/')).flat_map(|p| p.split('\\'))
}

pub fn matches(filepath: &str, extra: Option<&[Pattern]>, whitelist: Option<&[Pattern]>) -> bool {
    if let Some(list) = whitelist {
        for glob in list {
            if glob.matches(filepath) {
                return false;
            }
        }
    }

    for part in split_path(filepath) {
        if FOLDERS.contains(part) {
            return true;
        }
    }

    if let Some(extra) = extra {
        for glob in extra {
            if glob.matches(filepath) {
                return true;
            }
        }
    }

    for glob in FILE_GLOBS.iter() {
        if glob.matches(filepath) {
            return true;
        }
    }

    false
}
