# 任务 1 Codex CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 1。无前置任务。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/1-codex.md`。本项使用 `ACP_AGENT=acp-codex`、后端 `codex` 和目标 `acpdemo/codex/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

建卡时对现有 `127.0.0.1:42617` 的旧租户和 Rue.js 路径做了只读查询。连接列表为空，模型列表只返回 DeepSeek。用户已确认订阅账号已登录，首项开始时先用实际登录的开发网关及客户端请求范围重读。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/codex/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `codex` 受管安装、`acp-codex` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/codex/` 以及目录外差异。文件核对后按产物说明运行页面，输入文本检查实时计数，刷新确认恢复，并记录控制台错误。 保存脱敏回执并恢复临时配置。

## 执行记录

- 开发网关 PID 4206，工作区槽位 1，二进制 SHA-256 `ee7873ff0e1d2d868d2d6e920e1efb038436015b15fe8804d104b2bd178a2595`。实际桌面请求范围与历史租户不同，保留原订阅选择与启用预设。复用现有受管运行时，无需重装或编译 Rust。
- 使用原 Rue.js 工作区，目标最初不存在。原提示在独立 ACP 聊天中正常结束，原会话补写 favicon 后通过 Chrome 复验及 Vite 生产构建。会话回读、工具写入、HTTP、SSE 和订阅用量见 [脱敏回执](../../../docs/dev/acp/ACP验收.md#codex-cli-回执openai-订阅)。
- 目录外 Git 状态一致。普通文件摘要观察到 5 个 Git 忽略的 RustCodeGraph 运行文件变化，涉及 `daemon.log`、`daemon.pid`、`rustcodegraph.db`、`rustcodegraph.db-shm`、`rustcodegraph.db-wal`。网关在首个模型请求前启动了本轮的 RustCodeGraph 进程。验收浏览器与 Vite 已关闭，连接选择和 ACP 预设未作临时调整。
- 私有证据存于权限 0700 的 `~/.shiju-harness-dev/acp-codex-subscription.ClpWVrBF/`，请求头权限为 0600。若需要从空目录重跑，按公共规则使用 Rue.js 私有副本。
- 脱敏回执提交 `509a93a461`。任务卡保留供后续任务查证。
