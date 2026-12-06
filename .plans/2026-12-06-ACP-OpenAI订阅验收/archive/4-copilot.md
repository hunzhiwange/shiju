# 任务 4 GitHub Copilot 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 4。任务 3 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/4-copilot.md`。本项使用 `ACP_AGENT=acp-copilot`、后端 `copilot` 和目标 `acpdemo/copilot/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/copilot/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `copilot` 受管安装、`acp-copilot` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/copilot/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 执行记录

- 复用 macOS ARM 开发网关 `127.0.0.1:42617`，PID 51321，二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`。使用原 Rue.js 工作区，起始目标目录不存在。
- 首轮 HTTP 200、curl 0、2.246 秒，SSE 有 1 个 `chat.error`，首个断点为受审 v2 运行时缺失。本机原有 v1，安装列表已显示存在。受管安装接口 HTTP 200、curl 0、1.765 秒。新入口解析到 `embedded/index.js`，版本 1.0.105，检查退出 0，SHA-256 为 `19f4cb854302397bdd880f5cde12ed069d373a630dce3f09a60e62b8ac8fcc4c`。
- 沿用原会话复验，HTTP 200、curl 0、132.122 秒，1 个 `chat.done`、0 个 `chat.error`，4 个成功编辑事件对应 3 个文件。执行中 ACP 已连接，结束后仍可读回 `session_model / openai/gpt-6.2-sol`。同会话的 9 条中继请求全部成功，请求和响应模型一致。
- 静态核对、模块语法检查和 Copilot 在同一请求内的 Chrome 复测通过。目录外 Git 状态一致，文件摘要仅有 3 个 RustCodeGraph 忽略运行文件变更。未调整预设或项目连接，配置读回与基线一致，保留受管 v2 安装修复。
- 原始证据仅保存于权限为 0700 的 `~/.shiju-harness-dev/acp-copilot-subscription.GKMRsig2/`，请求头权限为 0600。 [脱敏回执](../../../docs/dev/acp/ACP验收.md#github-copilot-回执openai-订阅)提交 `9070e2a36e`。
