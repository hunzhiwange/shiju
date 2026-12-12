use super::metacharacters::MetacharactersValidator;
use crate::shell::ast::parse_command;
use crate::shell::security::{SecurityCategory, SecurityValidator, Severity};

#[test]
fn name_is_stable() {
    assert_eq!(MetacharactersValidator.name(), "metacharacters");
}

#[test]
fn blocks_chaining_and_dynamic_shell_entrypoints() {
    for command in ["case x in a) echo ok;; esac", "eval echo secret", ". ./env"] {
        let findings = MetacharactersValidator.validate(&parse_command(command));
        assert_eq!(findings[0].severity, Severity::Block);
    }

    let findings = MetacharactersValidator.validate(&parse_command("exec ./tool"));
    assert_eq!(findings[0].category, SecurityCategory::PrivilegeEscalation);
    assert!(!findings[0].message.contains("secret-value"));
}

#[test]
fn allows_plain_command() {
    assert!(MetacharactersValidator.validate(&parse_command("echo ok")).is_empty());
}
