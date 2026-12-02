//! 跨平台子进程启动参数的组装辅助。

#[cfg(not(windows))]
use shell_command::tokio_command;
use std::collections::HashMap;
use std::ffi::OsStr;
#[cfg(windows)]
use std::ffi::OsString;
use std::io;
use std::path::Path;
use tokio::process::Command;

#[cfg(windows)]
use shell_command::windows_path::{executable_candidate, executable_candidates};
#[cfg(windows)]
use std::path::{Component, PathBuf};

#[cfg(test)]
#[path = "spawn_command_options_tests.rs"]
mod spawn_command_options_tests;

#[cfg(windows)]
fn resolve_windows_command(
    program: &Path,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    cwd: Option<&Path>,
) -> io::Result<PathBuf> {
    let invalid_name = program.as_os_str().as_encoded_bytes().last()
        .is_none_or(|byte| matches!(byte, b'/' | b'\\'))
        || program.components().any(|part| {
            matches!(part, Component::Normal(name) if name.as_encoded_bytes().contains(&b':'))
        });
    if invalid_name {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid Windows command path"));
    }
    let mut components = program.components();
    let explicit = components.next().is_some_and(|part| !matches!(part, Component::Normal(_)))
        || components.next().is_some();
    let mut found = None;
    if explicit {
        let path = if program.is_absolute() {
            program.to_path_buf()
        } else if program.has_root()
            || matches!(program.components().next(), Some(Component::Prefix(_)))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Ambiguous Windows command path",
            ));
        } else {
            let base = match cwd {
                Some(cwd) => std::path::absolute(cwd)?,
                None => std::env::current_dir()?,
            };
            base.join(program)
        };
        if let (Some(parent), Some(file)) = (path.parent(), path.file_name()) {
            found = executable_candidates(Path::new(file), [parent.to_path_buf()], pathext).next();
        }
    } else if let Some(path) = path {
        found = executable_candidates(program, std::env::split_paths(path), pathext).next();
    }
    let resolved = found.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Windows command not found on the effective PATH or at its explicit path",
        )
    })?;
    let extension = resolved.extension().and_then(OsStr::to_str).map(str::to_ascii_lowercase);
    if !matches!(extension.as_deref(), Some("exe" | "com" | "bat" | "cmd"))
        && !(explicit && matches!(extension.as_deref(), Some("js" | "cjs" | "mjs")))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unsupported Windows command extension",
        ));
    }
    Ok(resolved)
}

#[cfg(windows)]
fn pin_windows_command(path: &Path) -> io::Result<PathBuf> {
    let target = path.canonicalize()?;
    if !executable_candidate(&target)
        || !matches!((path.extension(), target.extension()), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid Windows command target"));
    }
    Ok(target)
}

// Recognize the npm cmd-shim template for Node without flags or environment assignments.
// Other batch files retain their own behavior and the restricted batch argument contract.
#[cfg(windows)]
fn npm_node_entry(shim: &Path) -> io::Result<Option<PathBuf>> {
    use std::io::Read;

    if !shim.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cmd")) {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(shim)?.take(8193).read_to_end(&mut bytes)?;
    if bytes.len() > 8192 {
        return Ok(None);
    }
    let Ok(content) = std::str::from_utf8(&bytes) else {
        return Ok(None);
    };
    let content = content.replace("\r\n", "\n");
    let Some(tail) = content.strip_prefix(concat!(
        "@ECHO off\nGOTO start\n:find_dp0\nSET dp0=%~dp0\nEXIT /b\n:start\nSETLOCAL\nCALL :find_dp0\n\n",
        "IF EXIST \"%dp0%\\node.exe\" (\n  SET \"_prog=%dp0%\\node.exe\"\n) ELSE (\n  SET \"_prog=node\"\n)\n\n",
        "endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & ",
        "set PATHEXT=%PATHEXT:;.JS;=;% & \"%_prog%\"  \"%dp0%\\",
    )) else {
        return Ok(None);
    };
    let Some(relative) = tail.strip_suffix("\" %*\n") else {
        return Ok(None);
    };
    let directory = shim.parent().expect("resolved shim has a parent");
    let (package_root, relative) = if let Some(relative) = relative.strip_prefix(r"..\") {
        if !directory.file_name().is_some_and(|name| name.eq_ignore_ascii_case(".bin")) {
            return Ok(None);
        }
        (directory.parent().expect(".bin has a parent").to_path_buf(), relative)
    } else if let Some(relative) = relative.strip_prefix(r"node_modules\") {
        (directory.join("node_modules"), relative)
    } else {
        return Ok(None);
    };
    if !package_root.file_name().is_some_and(|name| name.eq_ignore_ascii_case("node_modules"))
        || relative.contains([':', '"', '%', '!', '^'])
        || relative.chars().any(char::is_control)
    {
        return Ok(None);
    }
    let relative = Path::new(relative);
    if !relative.components().all(|part| matches!(part, Component::Normal(_)))
        || !relative.extension().is_some_and(|ext| {
            ["js", "cjs", "mjs"].iter().any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
    {
        return Ok(None);
    }
    let entry = pin_windows_command(&package_root.join(relative))?;
    if !entry.starts_with(package_root.canonicalize()?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "npm entry is outside its node_modules directory",
        ));
    }
    Ok(Some(entry))
}

#[cfg(windows)]
fn windows_spawn_command(
    program: &Path,
    args: &[impl AsRef<OsStr>],
    cwd: Option<&Path>,
    overrides: &HashMap<String, String>,
) -> io::Result<Command> {
    let effective_value = |name: &str| -> io::Result<Option<OsString>> {
        let mut values = overrides.iter().filter(|(key, _)| key.eq_ignore_ascii_case(name));
        let value = values.next().map(|(_, value)| OsString::from(value));
        if values.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Conflicting Windows PATH or PATHEXT overrides",
            ));
        }
        Ok(value.or_else(|| std::env::var_os(name)))
    };
    let path = effective_value("PATH")?;
    let pathext = effective_value("PATHEXT")?;
    let resolved = resolve_windows_command(
        program,
        path.as_deref(),
        pathext.as_deref().and_then(OsStr::to_str),
        cwd,
    )?;
    let target = pin_windows_command(&resolved)?;
    let extension = target.extension().and_then(OsStr::to_str).map(str::to_ascii_lowercase);
    let batch = matches!(extension.as_deref(), Some("cmd" | "bat"));

    let npm_entry = if batch { npm_node_entry(&target)? } else { None };
    let node_entry = npm_entry
        .as_ref()
        .or_else(|| matches!(extension.as_deref(), Some("js" | "cjs" | "mjs")).then_some(&target));
    if let Some(entry) = node_entry {
        let adjacent_node = target.with_file_name("node.exe");
        let node = if npm_entry.is_some() && executable_candidate(&adjacent_node) {
            adjacent_node
        } else {
            resolve_windows_command(Path::new("node.exe"), path.as_deref(), None, None)?
        };
        let mut command = Command::new(pin_windows_command(&node)?);
        command.arg(entry);
        return Ok(command);
    }

    if batch {
        // Rust starts the system cmd.exe with AutoRun and delayed expansion disabled
        // for an absolute .cmd/.bat. A shim may parse its arguments again with %*.
        let safe_path = target.to_str().is_some_and(|path| {
            !path.contains(['%', '!', '^', '"', '&', '|', '<', '>'])
                && !path.chars().any(char::is_control)
        });
        let safe_args = args.iter().all(|arg| {
            arg.as_ref().to_str().is_some_and(|arg| {
                !arg.is_empty()
                    && !arg.ends_with('\\')
                    && arg.chars().all(|ch| {
                        if ch.is_ascii() {
                            ch.is_ascii_alphanumeric() || " -_./\\:@=,+".contains(ch)
                        } else {
                            !ch.is_control()
                        }
                    })
            })
        });
        if !safe_path || !safe_args {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Windows batch command cannot safely forward its path or arguments; use an EXE or Node entry",
            ));
        }
    }
    Ok(Command::new(target))
}

/// Resolve a command and bind its arguments before it can be spawned.
pub fn build_spawn_command(
    command_name: impl AsRef<OsStr>,
    args: &[impl AsRef<OsStr>],
    cwd: Option<&Path>,
    env_overrides: &HashMap<String, String>,
) -> io::Result<Command> {
    let command_name = command_name.as_ref();

    #[cfg(windows)]
    let mut command = windows_spawn_command(Path::new(command_name), args, cwd, env_overrides)?;

    #[cfg(target_os = "linux")]
    let mut command = if env_overrides.contains_key("PATH") {
        // Let exec search the child's PATH from the child's working directory.
        Command::new(command_name)
    } else if let Some(name) =
        command_name.to_str().filter(|name| !name.contains('/') && *name == name.trim())
    {
        tokio_command(name)
    } else {
        let mut command = Command::new(command_name);
        shell_command::apply_augmented_path_tokio_command(&mut command);
        command
    };

    #[cfg(not(any(windows, target_os = "linux")))]
    let mut command = tokio_command(command_name.to_string_lossy().as_ref());

    command.args(args).envs(env_overrides);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    Ok(command)
}
