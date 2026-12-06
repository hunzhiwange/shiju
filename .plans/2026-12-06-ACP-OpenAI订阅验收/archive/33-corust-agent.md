# 任务 33 Corust Agent 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 33。任务 32 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `bc9d1d972c` 的 `.plans/2026-11-12-ACP缺失接入/32-Corust-Agent-验收.md`。本项使用 `ACP_AGENT=acp-corust-agent`、后端 `corust-agent` 和目标 `acpdemo/corust-agent/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/corust-agent/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `corust-agent` 受管安装、`acp-corust-agent` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/corust-agent/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

- 第 32 项已归档并恢复。共有开发网关在 `127.0.0.1:42617`，PID 91344。使用原 Rue.js 工作区，目标初始不存在。受管安装读回为 true，能力为 `session_model=supported`，版本为 0.6.0 Darwin arm64。安装合约的四个 v4 文件摘要一致。内置预设为 `acp-corust-agent / corust-agent`，基线停用。项目 OpenAI `chatgpt-token-sharing` 已选中且可推理，`/v1/provider` 含指定模型，同范围 `/v1/models` 未列出该模型。
- 原提示首轮 HTTP 200、curl 0、0.717701 秒，1 个 `chat.error`、0 个 `chat.done`。修复 Apple 芯片上受管 Corust 的 Chat → 官方 Bearer Responses 准入后，原会话在继承的 MCP 挂载阶段失败，HTTP 200、curl 0、4.110160 秒。归档后以临时空 MCP 选择启动替代会话，HTTP 200、curl 0、3.739063 秒，SSE 报中继 422。合成原生回环确认客户端固定发送 `temperature: 0.5`。中继仅在已绑定订阅的受管路径移除该默认值，拒绝其他显式采样值。
- 最终槽位 1 的开发网关构建退出 0，耗时 1 分 16 秒，二进制 SHA-256 为 `a856ce6f718339930514f0b6ef10beb5958e4e43448777be537d38a3dd833c09`。第二次完整重放原提示 HTTP 200、curl 0、15.194645 秒，1 个 `chat.done`、0 个 `chat.error`。搜索依赖缺失后该轮只读取。两次对已有原生会话发起继续请求均收到 Corust 明确的 fresh-session 拒绝，已归档。
- 确认目标目录与 Rue API 后，由 Corust 新会话逐次创建三个文件。三次分别为 14.432985、17.528402、15.456870 秒，均 HTTP 200、curl 0、1 个 `chat.done`、0 个 `chat.error`，每次均有一个与落盘文件对应的原生编辑完成事件。摘要读回预设、后端和 `full_access=true`，执行中 API 读回 `connected=true`，终态仍为 `session_model / openai/gpt-6.2-sol`。三个写入会话合计六条 HTTP 200 中继账本记录，请求和响应模型均为 `gpt-6.2-sol`。首次完整原提示及补充写入证据分开保存。
- `index.html` 引用本地 `editor.tsx`，根 Vite 配置将 `@rue-js/rue` 指向工作区源码。静态检查发现委托事件的 `currentTarget` 可能为挂载根。Corust 读回文件后停止等待确认，本地将输入处理改用 `event.target`，同时移除错误的启动注释并修正重复的 `main`。原版、补丁及修改后文件均已保存。TSX 经 Babel 语法解析，静态核对字数、`localStorage` 草稿读写和 README 启动步骤。未运行页面、浏览器或前端构建。
- 槽位 1 执行选模准入、Corust Responses 中继及绑定连接夹具契约定向测试，各命中 1 项并通过。中继先复现 422，再验证正常默认值与工具结果续轮。macOS 原生绑定组合夹具运行 1 项，API key 用例未捕获预期上游请求，未到达订阅用例。未执行桌面编译或全仓回归。
- Rue.js 普通文件摘要从 6115 项变为 6119 项。三个目标文件为新增，目标外只出现五个 Git 忽略的 RustCodeGraph 运行文件差异。Git 短状态与基线相等。有效预设及连接读回与基线一致。原始配置保留等效的 Corust 停用覆写，另有非 ACP 的 `channels_config` 差异。本项配置写入仅针对 Corust 预设。三个临时网关均退出 0，端口关闭，共有开发网关继续监听。
- 原始证据位于本机 0700 目录 `~/.shiju-harness-dev/acp-corust-subscription.9EUPEy22/`，请求头文件为 0600。逐次 HTTP、退出码、SSE、会话和工具写入摘要见 `chat.audit.jsonl`，局部修正见目录内的 `component-local.patch`。

[订阅回执](../../../docs/dev/acp/ACP验收.md#corust-agent-回执openai-订阅)
