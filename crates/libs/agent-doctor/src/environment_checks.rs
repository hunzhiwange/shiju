use super::{COMMAND_VERSION_PREVIEW_CHARS, DiagItem, utils::truncate_for_display};

pub(super) fn check_environment(items: &mut Vec<DiagItem>) {
    let cat = "environment";

    check_command_available("git", &["--version"], cat, items);

    let shell = std::env::var("SHELL").unwrap_or_default();
    if shell.is_empty() {
        items.push(DiagItem::warn(cat, "$SHELL not set"));
    } else {
        items.push(DiagItem::ok(cat, format!("shell: {shell}")));
    }

    if std::env::var("HOME").is_ok() || std::env::var("USERPROFILE").is_ok() {
        items.push(DiagItem::ok(cat, "home directory env set"));
    } else {
        items.push(DiagItem::error(cat, "neither $HOME nor $USERPROFILE is set"));
    }

    check_command_available("curl", &["--version"], cat, items);
}

pub(super) fn check_command_available(
    command: &str,
    args: &[&str],
    category: &'static str,
    items: &mut Vec<DiagItem>,
) {
    match std::process::Command::new(command)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
    {
        Ok(output) if output.status.success() => {
            let version = String::from_utf8_lossy(&output.stdout);
            let first_line = version.lines().next().unwrap_or("").trim();
            let display = truncate_for_display(first_line, COMMAND_VERSION_PREVIEW_CHARS);
            items.push(DiagItem::ok(category, format!("{command}: {display}")));
        }
        Ok(_) => {
            items.push(DiagItem::warn(category, format!("{command} found but returned non-zero")));
        }
        Err(_) => {
            items.push(DiagItem::warn(category, format!("{command} not found in PATH")));
        }
    }
}
