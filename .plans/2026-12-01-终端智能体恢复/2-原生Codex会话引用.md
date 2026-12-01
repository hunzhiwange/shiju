# 任务 2 · 原生 Codex 会话引用

先阅读并遵守 [公共执行规则](plan.md)。

批次 2，依赖任务 1。状态为未开始。来源为 Herdr 的 Codex `SessionStart` 集成。

## 文件与目标

在 `crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/native.rs` 接入原生 Codex 的捕获和恢复，使用同目录新增的 `codex_resume.rs` 和独立测试。`cli_workbench/child_access.rs` 负责隔离回传入口，`crates/libs/gateway-agent-apps/src/launch.rs` 负责调用经授权的命令构造。复用 `crates/libs/app-sessions/src/resume.rs` 的 `build_resume_plan`，以及 `app-session-codex` 的日志格式和根目录校验。

## 实施步骤

1. 对显式启用恢复的原生 Codex 启动绑定一次性会话回传。先核对当前安装的 `SessionStart` 能力与信任配置，再使用进程级受管集成。回调仅携带会话引用和验证所需的来源元数据，经会话、项目、代次和短期凭据认证。先登记允许上报的启动槽位，处理 Agent 在 PTY 登记前到达的事件。禁止修改全局 Codex 配置或使用跳过信任的启动参数。不能安全接入时显示恢复不可用。
2. 将报告与受管启动、实现允许的 Codex 目录、根会话元数据、规范化 cwd、当前执行宿主和安装实例绑定。拒绝子代理、陈旧事件、越界或符号链接文件、其他进程的报告以及目录不一致。读取已有日志只用于确认精确会话引用，不按最近时间或 cwd 猜测绑定。
3. 恢复时复用原生恢复计划的权限、安装与历史校验，使用固定的 `codex resume <id>` 参数构造 `Command`，交给现有网关 `WorkbenchPty`。凭据按当前会话重建。用户需要额外权限、历史缺失或 CLI 不支持时显示具体结果。认定重新打开应有匹配原会话 ID 的确认，创建 PTY 成功只进入启动中。

## 验证

新增 `workbench_recovery_native_codex_` 定向测试。用临时历史目录、模拟 Codex 子进程和真实 PTY 检查精确 argv、启动早期报告、同目录双会话、拒绝伪造身份、越界路径和子代理报告、恢复未确认及已撤销授权。实现前预期无法记录精确会话引用或构造受控恢复。

在仓库根目录运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib workbench_recovery_native_codex_`。通过条件包括原引用被确认，所有拒绝路径均未启动新 Agent，实际测试数量有效。
