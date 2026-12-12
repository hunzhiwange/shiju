use super::shell_lexer::{skip_env_assignments, split_unquoted_segments};
use super::types::CommandRiskLevel;

pub fn classify_command_risk(command: &str) -> CommandRiskLevel {
    let mut saw_medium = false;

    for segment in split_unquoted_segments(command) {
        let cmd_part = skip_env_assignments(&segment);
        let mut words = cmd_part.split_whitespace();

        let Some(base_raw) = words.next() else {
            continue;
        };

        let base = base_raw.rsplit('/').next().unwrap_or("").to_ascii_lowercase();

        let args: Vec<String> = words.map(|w| w.to_ascii_lowercase()).collect();
        let joined_segment = cmd_part.to_ascii_lowercase();

        if is_high_risk_command(&base, &joined_segment) {
            return CommandRiskLevel::High;
        }

        saw_medium |= is_medium_risk_command(&base, &args);
    }

    if saw_medium { CommandRiskLevel::Medium } else { CommandRiskLevel::Low }
}

fn is_high_risk_command(base: &str, joined_segment: &str) -> bool {
    if matches!(
        base,
        "rm" | "mkfs"
            | "dd"
            | "shutdown"
            | "reboot"
            | "halt"
            | "poweroff"
            | "sudo"
            | "su"
            | "chown"
            | "chmod"
            | "useradd"
            | "userdel"
            | "usermod"
            | "passwd"
            | "mount"
            | "umount"
            | "iptables"
            | "ufw"
            | "firewall-cmd"
            | "curl"
            | "wget"
            | "nc"
            | "ncat"
            | "netcat"
            | "scp"
            | "ssh"
            | "ftp"
            | "telnet"
    ) {
        return true;
    }

    if joined_segment.contains("rm -rf /")
        || joined_segment.contains("rm -fr /")
        || joined_segment.contains(":(){:|:&};:")
    {
        return true;
    }

    false
}

fn is_medium_risk_command(base: &str, args: &[String]) -> bool {
    match base {
        "git" => args.first().is_some_and(|verb| {
            matches!(
                verb.as_str(),
                "commit"
                    | "push"
                    | "reset"
                    | "clean"
                    | "rebase"
                    | "merge"
                    | "cherry-pick"
                    | "revert"
                    | "branch"
                    | "checkout"
                    | "switch"
                    | "tag"
            )
        }),
        "npm" | "pnpm" | "yarn" => args.first().is_some_and(|verb| {
            matches!(
                verb.as_str(),
                "install" | "add" | "remove" | "uninstall" | "update" | "publish"
            )
        }),
        "cargo" => args.first().is_some_and(|verb| {
            matches!(verb.as_str(), "add" | "remove" | "install" | "clean" | "publish")
        }),
        "touch" | "mkdir" | "mv" | "cp" | "ln" => true,
        _ => false,
    }
}

#[cfg(test)]
#[path = "risk_tests.rs"]
mod risk_tests;
