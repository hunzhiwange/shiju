# 任务 7 · 托管 Codex 会话恢复

先阅读并遵守 [公共执行规则](plan.md)。

批次 4，依赖任务 3。状态为未开始。来源为当前 `CliWorkbenchTarget::ManagedCodex`。

## 文件与目标

修改 `crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/{managed_codex,native}.rs` 和同目录的独立测试。复用 `crates/libs/llm-runtime/src/acp/model_source/drivers/codex.rs` 的隔离历史权限校验和现有网关 Relay 创建路径。此任务持有上述原生文件的托管分支，不写任务 6 的 ACP 分支或共享 DTO。

## 实施步骤

1. 查证当前经校验的托管 Codex 二进制实际从何处读写历史。原生 TUI 直接由网关启动，它使用临时 `CODEX_HOME`。ACP 适配器使用的 `SHIJU_CODEX_HISTORY_HOME` 不能直接视为 TUI 同样支持。用受控夹具和真实版本验证可持久化的历史路径与恢复行为。
2. 在已核实的 TUI 支持方式下，将历史与临时启动配置分离。私有历史以 ShiJu 会话、用户、项目和模型来源为键，目录权限和符号链接检查沿用已有模式；临时配置、Relay 地址和令牌继续逐次生成。绝不落盘令牌或复用旧的连接凭据。
3. 重开时再次核验二进制、项目、账户、模型授权和路由，从同一隔离历史恢复准确会话 ID。查证重建临时 provider 标识后 Codex 是否仍会打开同一线程并使用当前核准的模型路由。无法证明则保留不可恢复状态，避免转用个人账号历史、默认模型或其他路由。过程与任务 3 的状态保持一致。

## 验证

新增 `workbench_recovery_managed_codex_` 用例，先用临时配置消失后无法打开同一线程的夹具证明缺口。完成后验证同会话隔离历史可重新打开、新 Relay 和已授权模型生效、权限撤回时阻断、其他用户目录不可读，并查看运行凭据未落盘。真实受审二进制的原生模式需要在现行 macOS ARM64 支持范围实机核实，成功后才能对外报告此目标支持自动恢复。

在仓库根目录运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib workbench_recovery_managed_codex_`。若调整 Codex 历史权限共享实现，运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_model_source_codex_history_`，确认测试数量有效。交付同线程、权限和凭据隔离证据。
