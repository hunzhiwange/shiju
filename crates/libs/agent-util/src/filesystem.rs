use std::path::{Path, PathBuf};

pub fn exists(p: impl AsRef<Path>) -> bool {
    std::fs::metadata(p).is_ok()
}

pub fn is_dir(p: impl AsRef<Path>) -> bool {
    std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn normalize_path(p: impl AsRef<Path>) -> PathBuf {
    let p = p.as_ref();
    if cfg!(windows) {
        std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
    } else {
        p.to_path_buf()
    }
}

pub fn contains(parent: impl AsRef<Path>, child: impl AsRef<Path>) -> bool {
    let parent = parent.as_ref();
    let child = child.as_ref();
    if let (Ok(p), Ok(c)) = (std::fs::canonicalize(parent), std::fs::canonicalize(child)) {
        return c.starts_with(&p);
    }
    child.starts_with(parent)
}

pub fn overlaps(a: impl AsRef<Path>, b: impl AsRef<Path>) -> bool {
    contains(a.as_ref(), b.as_ref()) || contains(b.as_ref(), a.as_ref())
}

pub async fn find_up<P: AsRef<Path>, S: AsRef<Path>>(
    target: &str,
    start: P,
    stop: Option<S>,
) -> Vec<PathBuf> {
    let mut current = start.as_ref().to_path_buf();
    let stop = stop.map(|p| p.as_ref().to_path_buf());
    let mut result = Vec::new();

    loop {
        let search = current.join(target);
        if exists(&search) {
            result.push(search);
        }
        if stop.as_ref().is_some_and(|s| *s == current) {
            break;
        }
        let Some(parent) = current.parent().map(|p| p.to_path_buf()) else { break };
        if parent == current {
            break;
        }
        current = parent;
    }
    result
}

pub fn up<P: AsRef<Path>, S: AsRef<Path>>(
    targets: &[&str],
    start: P,
    stop: Option<S>,
) -> Vec<PathBuf> {
    let mut current = start.as_ref().to_path_buf();
    let stop = stop.map(|p| p.as_ref().to_path_buf());
    let mut result = Vec::new();

    loop {
        for target in targets {
            let search = current.join(target);
            if exists(&search) {
                result.push(search);
            }
        }
        if stop.as_ref().is_some_and(|s| *s == current) {
            break;
        }
        let Some(parent) = current.parent().map(|p| p.to_path_buf()) else { break };
        if parent == current {
            break;
        }
        current = parent;
    }
    result
}

pub fn glob_up<P: AsRef<Path>, S: AsRef<Path>>(
    pattern: &str,
    start: P,
    stop: Option<S>,
) -> Vec<PathBuf> {
    let mut current = start.as_ref().to_path_buf();
    let stop = stop.map(|p| p.as_ref().to_path_buf());
    let mut result = Vec::new();

    loop {
        let pat = current.join(pattern).to_string_lossy().to_string();
        if let Ok(paths) = glob::glob(&pat) {
            for p in paths.flatten() {
                if p.is_file() {
                    result.push(p);
                }
            }
        }
        if stop.as_ref().is_some_and(|s| *s == current) {
            break;
        }
        let Some(parent) = current.parent().map(|p| p.to_path_buf()) else { break };
        if parent == current {
            break;
        }
        current = parent;
    }
    result
}
