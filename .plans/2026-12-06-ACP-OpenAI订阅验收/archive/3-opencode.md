# 任务 3 OpenCode 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 3。任务 2 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/3-opencode.md`。本项使用 `ACP_AGENT=acp-opencode`、后端 `opencode` 和目标 `acpdemo/opencode/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/opencode/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `opencode` 受管安装、`acp-opencode` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/opencode/` 以及目录外差异。文件核对后按产物说明运行页面，输入文本检查实时计数，刷新确认恢复，并记录控制台错误。 保存脱敏回执并恢复临时配置。

## 执行记录

- 复用开发网关 PID 51321 与原 Rue.js 工作区，起始目标目录不存在。网关二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`，未重建或重启。OpenCode 受审二进制版本 1.19.5，SHA-256 为 `6749a41bbb0c4625cc171705587b6e37a6f1d1068329f238efc2054f83c4b519`。开发网关安装、预设、项目连接及选模取证均成功。`/v1/provider` 包含 `gpt-6.2-sol`，`/v1/models` 返回网关默认模型。无会话能力接口返回 `unsupported_cli`，执行中会话 ACP 选项返回已支持并连接。
- 原提示和同会话 favicon 修复均得到 HTTP 200、curl 0、1 个 `chat.done` 和 0 个 `chat.error`。原请求成功新增 6 个文件，修复更新页面入口。按会话标识关联的中继账本分别记录 14 条和 4 条成功请求，模型均为 `gpt-6.2-sol`。绑定和时延见 [脱敏回执](../../../docs/dev/acp/ACP验收.md#opencode-回执openai-订阅)。
- Chrome 首轮计数、刷新恢复和清空正确，默认图标 HTTP 404。内联图标修复后控制台错误和资源错误均为 0，Vite 生产构建通过。目标目录外的 Git 状态一致，普通文件摘要记录到 5 个 RustCodeGraph 忽略运行文件变化。预设、连接选择、安装状态和无会话模型来源均与基线一致。验收 Vite 和 Chrome 已关闭。
- 原始证据保存在权限 0700 的 `~/.shiju-harness-dev/acp-opencode-subscription.AySJbMyb/`，请求头权限为 0600。验收回执提交 `8f0a251536`。
