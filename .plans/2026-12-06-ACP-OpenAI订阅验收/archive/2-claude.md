# 任务 2 Claude Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 2。任务 1 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `c8330f4283` 的 `.plans/2026-11-10-ACP安装与编辑器验收/2-claude.md`。本项使用 `ACP_AGENT=acp-claude`、后端 `claude` 和目标 `acpdemo/claude/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

历史 DeepSeek 回执记录 Claude 的 Messages 中继以 HTTP 422 拒绝，未进入工具。订阅轮按当前受管驱动的 Messages 与 Responses 路由重新核对首个断点。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/claude/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `claude` 受管安装、`acp-claude` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/claude/` 以及目录外差异。文件核对后按产物说明运行页面，输入文本检查实时计数，刷新确认恢复，并记录控制台错误。 保存脱敏回执并恢复临时配置。

## 执行记录

- 复用开发桌面的 OpenAI 订阅与原 Rue.js 工作区，开始时目标目录不存在。已启用的 `acp-claude` 对应受管 Claude ACP 0.26.0、SDK 0.2.96 和 Claude Code 2.1.96。适配器入口和 SDK 的 `cli.js` 摘要与安装合同一致。
- 旧网关首先在 `response.metadata` 转换失败。原请求在 SDK 重试后停止，耗时 122.766 秒。用工作区已有的元数据修复重建后，原会话在完成读取工具后遇到续轮中继 422，耗时 23.162 秒。定向诊断在同一会话复现 422，耗时 5.107 秒，确认拒绝位于路由选择。三轮外层请求均为 HTTP 200、curl 退出 0，SSE 分别有 1 个 `chat.error` 和 0 个 `chat.done`。补上 Claude Responses 路由对加密推理历史回放的能力声明，并移除临时诊断后再次构建。
- 原提示在同一会话复验，HTTP 200，curl 退出 0，耗时 134.007 秒。SSE 记录 1 个 `chat.done`、0 个 `chat.error` 和 4 个目标文件写入成功事件。同会话补内联 favicon，HTTP 200，curl 退出 0，耗时 48.032 秒，SSE 记录 1 个 `chat.done` 和 0 个 `chat.error`。会话选模和同会话中继账本见 [脱敏回执](../../../docs/dev/acp/ACP验收.md#claude-code-回执openai-订阅)。
- 按 README 启动后，Chrome 实测实时计数、混合文本、刷新恢复及清空后刷新，最终控制台错误和 HTTP 资源错误均为 0，Vite 生产构建通过。目录外 Git 状态一致。普通文件摘要显示 `.rustcodegraph` 下 5 个 Git 忽略的运行文件变化。验收 Vite 和 Chrome 已关闭，连接选择、预设和安装状态与基线一致。
- 网关槽位构建使用 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`。最终运行 PID 51321，二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`。原始证据及最终网关日志位于权限 0700 的 `~/.shiju-harness-dev/acp-claude-subscription.LbjTJTIo/`，请求头权限为 0600。
- 元数据转换定向测试实际执行 1 项并通过。现有中继测试的默认命令缺少 `tokio-util/rt`，因此编译阶段执行 0 项。改用 `python3 scripts/cargo_slot.py cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib claude_chatgpt_relay_streams_tools_within_the_bound_responses_contract` 后实际执行 1 项并通过，确认加密推理历史与工具结果同轮回放，并拒绝外部签名。

- 推理回放修复、定向测试和脱敏回执提交 `046923b946`。
