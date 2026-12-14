#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PermissionMode {
    #[default]
    Normal,
    AcceptEdits,
    AutoAccept,
}

const ACCEPT_EDITS_COMMANDS: &[&str] =
    &["mkdir", "touch", "rm", "rmdir", "mv", "cp", "chmod", "chown"];

impl PermissionMode {
    pub fn auto_allowed_commands(&self) -> &'static [&'static str] {
        match self {
            Self::AcceptEdits => ACCEPT_EDITS_COMMANDS,
            Self::Normal | Self::AutoAccept => &[],
        }
    }

    pub fn auto_allows_command(&self, command_name: &str) -> bool {
        match self {
            Self::AutoAccept => true,
            _ => self.auto_allowed_commands().contains(&command_name),
        }
    }
}
