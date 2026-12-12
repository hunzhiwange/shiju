use super::obfuscated_flags::ObfuscatedFlagsValidator;
use crate::shell::ast::parse_command;
use crate::shell::security::{SecurityCategory, SecurityValidator};

#[test]
fn name_is_stable() {
    assert_eq!(ObfuscatedFlagsValidator.name(), "obfuscated_flags");
}

#[test]
fn blocks_hidden_flag_spellings() {
    for command in [r"cmd $'\x2d\x2dhelp'", "cmd '' --force", "cmd 'x'-rf"] {
        let findings = ObfuscatedFlagsValidator.validate(&parse_command(command));
        assert_eq!(findings[0].category, SecurityCategory::Obfuscation);
    }
}

#[test]
fn allows_literal_flags() {
    assert!(ObfuscatedFlagsValidator.validate(&parse_command("cmd --help")).is_empty());
}
