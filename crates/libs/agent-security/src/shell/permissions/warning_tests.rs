use crate::shell::ast::parse_command;

use super::warning::get_destructive_warning;

#[test]
fn destructive_warning_detects_git_reset_hard() {
    let warning = get_destructive_warning(&parse_command("git reset --hard HEAD~1"));
    assert_eq!(warning.as_deref(), Some("This will discard all uncommitted changes"));
}

#[test]
fn destructive_warning_detects_database_deletes() {
    let warning = get_destructive_warning(&parse_command("sqlite3 db.sqlite 'DELETE FROM users'"));
    assert_eq!(warning.as_deref(), Some("This will delete rows from a table"));
}

#[test]
fn destructive_warning_ignores_safe_commands() {
    assert!(get_destructive_warning(&parse_command("git status")).is_none());
}

#[test]
fn destructive_warning_covers_static_glob_regex_and_prefix_rules() {
    assert_eq!(
        get_destructive_warning(&parse_command("rm -rf /tmp/demo")).as_deref(),
        Some("This will recursively delete files")
    );
    assert_eq!(
        get_destructive_warning(&parse_command("psql -c 'drop table sessions'")).as_deref(),
        Some("This will permanently delete a database table")
    );
    assert_eq!(
        get_destructive_warning(&parse_command("psql -c 'TRUNCATE TABLE logs'")).as_deref(),
        Some("This will delete all rows in a table")
    );
    assert_eq!(
        get_destructive_warning(&parse_command("kubectl delete pod api")).as_deref(),
        Some("This will delete a Kubernetes resource")
    );
    assert_eq!(
        get_destructive_warning(&parse_command("terraform destroy -auto-approve")).as_deref(),
        Some("This will destroy all Terraform-managed infrastructure")
    );
}
