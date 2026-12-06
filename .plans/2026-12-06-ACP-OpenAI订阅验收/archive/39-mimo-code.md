# 任务 39 MiMo Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 39。任务 38 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `f3a90eef41` 的 `.plans/2026-11-12-ACP缺失接入/39-MiMo-Code-验收.md`。本项使用 `ACP_AGENT=acp-mimo-code`、后端 `mimo-code` 和目标 `acpdemo/mimo-code/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/mimo-code/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `mimo-code` 受管安装、`acp-mimo-code` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/mimo-code/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 受管安装与选模

- 第 38 项已归档并恢复。复用原 Rue.js 工作区，初始目标目录为空缺。开发网关 PID 91344 持续监听回环 42617。修复版使用独立回环端口，二进制 SHA-256 为 `838fc2bf298fde30062458c9563707f2df1c31c1fb1ad63f3b12e4e9f6c37897`。
- 连接、提供商、模型、安装、预设和来源接口均为 HTTP 200、curl 0。项目已选中可推理的 OpenAI `chatgpt-token-sharing`，提供商目录的 `gpt-6.2-sol` 为 active。兼容模型列表未列出该模型。内置 `acp-mimo-code` 基线停用并继承 MCP。复验期间启用该预设并固定为空 MCP 列表。
- 初始受管安装状态为 false。安装接口 HTTP 200、curl 0、26.692181 秒。读回已安装，Darwin arm64 0.1.17 支持 `session_model`。受管入口为 `mimo-code-0.1.17-model-source-v1/mimo acp`，`--version` 退出 0。Mach-O arm64 入口 SHA-256 `27e6f97535b495022fddf3353276968fcdc4f4412538df8dc62709bfd8da3e6e` 与构建收据一致。安装作为本项验收产物保留。

### 请求终态与工具写入

- 原提示首轮 HTTP 200、curl 0、0.769302 秒。SSE 一个 `chat.error`，协议准入拒绝 Chat → Responses，会话推理账本为零。修复将 macOS ARM 的 MiMo Code 接入现有官方 OpenAI Token Sharing 中继，保留绑定账户、端点和会话校验。
- 修复版沿用原会话发送原提示，HTTP 200、curl 0、63.000746 秒，一个 `chat.done`、零个 `chat.error`。运行中读回 `acp-mimo-code / mimo-code`、`full_access=true`、`connected=true` 与 `session_model / openai/gpt-6.2-sol`。该会话的八条中继账本记录均为 OpenAI HTTP 200，请求和响应模型均是 `gpt-6.2-sol`。
- 原生 `write` 与 `edit` 发出宿主写入后，重复的原生落盘被现有 Seatbelt 策略拒绝，SSE 工具状态报错。实际 `index.html` 与最终 `edit` 的完整内容一致。助手误判页面落盘失败，遗漏运行说明。
- 同会话补写请求遭原生会话恢复拒绝，HTTP 200、curl 0、3.092416 秒，一个 `chat.error`。归档前次并读回。替代会话只补写 README，HTTP 200、curl 0、22.034881 秒，一个 `chat.done`、零个 `chat.error`。README 与工具写入内容一致，且在原生报错后由工具成功读回。替代会话另有五条 OpenAI HTTP 200 同模型推理记录。两次会话结束后均读回连接已释放，绑定模型仍保留。

### 产物、定向验证与恢复

- 只生成 `acpdemo/mimo-code/index.html` 和 `README.md`。静态核对 import map 指向仓库内 Rue 浏览器构建，确认 `effect` 与 `ref` 导出。`textarea` 输入触发非空白字素计数和 `localStorage` 保存，初始化读取同一键。说明中的浏览器构建脚本存在，给出了回环静态服务器命令与页面地址。未运行页面、浏览器、页面构建或桌面构建。
- 槽位 1 串行执行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`、`python3 scripts/cargo_slot.py cargo test -p llm-runtime --lib managed_chat_subscriptions_require_bound_official_responses`、`python3 scripts/cargo_slot.py cargo test -p model-transport --features test-support,tokio-util/rt --lib mimo_code_subscription_replays_bound_responses_tool_history`，全部退出 0。两项测试各命中一项，覆盖绑定选模和流式工具 ID 回放、取消与撤权。目标和构建目录均为当前检出的 `target/rust-slot-1` 绝对路径。未执行整套原生平台夹具。
- Rue.js 普通文件从 6129 项增至 6133 项。目标外 Git 状态一致，普通文件差异只有四项 Git 忽略的 RustCodeGraph 运行文件。预设、项目连接以及安装后的来源能力均恢复原值。临时网关退出 0，原开发网关继续监听。
- 原始证据保存在本机开发数据目录 `acp-mimo-code-subscription.Wp1VlFi7/`，目录 0700，请求头 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#mimo-code-回执openai-订阅)
