use super::*;

#[test]
fn auto_resize_reflow_max_rows_uses_terminal_defaults() {
    let cases = [
        (TerminalKind::VsCode, VSCODE_MAX_ROWS),
        (TerminalKind::WindowsTerminal, WINDOWS_TERMINAL_MAX_ROWS),
        (TerminalKind::WezTerm, WEZTERM_MAX_ROWS),
        (TerminalKind::Alacritty, ALACRITTY_MAX_ROWS),
        (TerminalKind::Other, FALLBACK_MAX_ROWS),
    ];
    for (terminal, expected) in cases {
        assert_eq!(resize_reflow_max_rows_for(ResizeReflowCap::Auto, terminal), Some(expected));
    }
}

#[test]
fn configured_resize_reflow_max_rows_overrides_auto_detection() {
    assert_eq!(
        resize_reflow_max_rows_for(ResizeReflowCap::Limit(42), TerminalKind::VsCode),
        Some(42)
    );
}

#[test]
fn disabled_resize_reflow_max_rows_keeps_all_rows() {
    assert_eq!(
        resize_reflow_max_rows_for(ResizeReflowCap::Disabled, TerminalKind::Other),
        None
    );
}
