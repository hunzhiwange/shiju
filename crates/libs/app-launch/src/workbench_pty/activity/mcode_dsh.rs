//! Terminal status detection boundary for `mcode` (MiniMax Code, `@minimax-ai/code`)
//! and `dsh` (DeepSeek Harness, `@deepseek-ai/dsh`).
//!
//! Both `AppId::Mcode` (`"mcode"`, command `mcode`, distinct from Xiaomi MiMo Code
//! `@mimo-ai/cli` / command `mimo` / ACP key `"mimo-code"`) and `AppId::Dsh` (`"dsh"`,
//! command `dsh`) are `NativeCli`-only entries in `app-catalog` with no built-in ACP
//! adapter.
//!
//! Task 8 environment hand-off (`gateway-agent-apps/src/launch.rs` `workbench_native_env`):
//! - `AppId::Mcode => &[]`
//! - `AppId::Dsh => &[]`
//! Neither product has a verified non-intrusive terminal status reporting environment
//! variable. In Task 8's 13-app `NativeCli` matrix, both `"mcode"` and `"dsh"` must be
//! asserted as `ProcessState::Running` with `agent_activity == None`.
//!
//! Local host & repository audit evidence for retaining explicit `None`:
//! 1. `mcode` (`@minimax-ai/code`, installer `https://filecdn.minimax.chat/public/install.sh`):
//!    - Checked all `app-discovery` `PosixEnvironment` search paths (`$MCODE_INSTALL_DIR/bin`,
//!      `~/.minimax-code/bin`, `~/bin`, `~/.local/bin`, `~/.cargo/bin`, `~/.npm-global/bin`,
//!      `~/n/bin`, `~/.volta/bin`, `~/.asdf/shims`, `~/.pyenv/shims`,
//!      `~/.local/share/mise/shims`, `~/Library/pnpm`, `~/.local/share/pnpm`, `~/.bun/bin`,
//!      `/opt/homebrew/bin`, `/opt/local/bin`, `/usr/local/bin`, `/usr/bin`,
//!      `/opt/homebrew/Cellar/node/*/bin`, login shell `PATH`, `~/.shiju-harness*/bin`,
//!      `~/.shiju-agent/bin`), global `node_modules`, `~/.npm/_cacache`, and `~/Library/Caches`:
//!      `mcode` executable and `@minimax-ai/code` package are not installed or cached on host.
//!    - Checked `~/.minimax` (`MINIMAX_DATA_DIR` / `MAVIS_DATA_DIR` default): contains only
//!      `~/.minimax/skills`, with no `v2/sqlite/runtime-state.sqlite` or runtime config.
//!    - Note: `/opt/homebrew/Cellar/node/26.13.0_2/lib/node_modules/@mimo-ai/cli` (`v0.1.17`,
//!      binary `mimo`) is Xiaomi MiMoCode and must never be conflated with `"mcode"`.
//! 2. `dsh` (`@deepseek-ai/dsh`):
//!    - Checked all `app-discovery` `PosixEnvironment` search paths, login shell `PATH`,
//!      global `node_modules`, `~/.npm/_cacache`, and `~/Library/Caches`: `dsh` executable and
//!      `@deepseek-ai/dsh` package are not installed or cached on host.
//!    - Checked `~/.dsh` (`DSH_HOME` default): contains only empty `~/.dsh/skills`, with no
//!      `profiles/` or `sessions/`.
//!    - Repository adapters (`app-session-native/src/dsh.rs`, `app-mcp/src/mcp/adapters/dsh.rs`,
//!      `gateway-agent-apps/src/launch.rs`) and local reference docs only cover config/session
//!      files, `dsh web`, `dsh acp`, and `dsh --profile headless`; no interactive CLI/TUI source
//!      or captured PTY byte specimen exists locally.
//!
//! Per plan rules against pseudo-support, `detect` returns explicit `None` for `"mcode"` and
//! `"dsh"` without touching `snapshot.screen()` (zero `vt100::Parser` allocation) and without
//! guessing from `mimo` screens, model names, generic `OSC 9;4`, titles, or unverified `OSC 7501`.

use super::{ProgramStatus, Snapshot};

pub(super) fn detect(app_id: &str, _snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    match app_id {
        "mcode" | "dsh" => None,
        _ => None,
    }
}

#[cfg(test)]
#[path = "mcode_dsh_tests.rs"]
mod tests;
