# 任务 41 aionrs 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 41。任务 40 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `c70529c13c` 的 `.plans/2026-11-12-ACP缺失接入/42-aionrs-验收.md`。本项使用 `ACP_AGENT=acp-aionrs`、后端 `aionrs` 和目标 `acpdemo/aionrs/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/aionrs/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `aionrs` 受管安装、`acp-aionrs` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/aionrs/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 2026-12-07 脱敏回执

### 受管安装与订阅

- 第 40 项已经归档并恢复环境。复用原 Rue.js 工作区，初始目标目录不存在。验收预建空的 `acpdemo/aionrs/`，用 `SHIJU_AIONRS_WRITE_ROOT` 限定原生写入。原开发网关 PID 91344 持续监听回环 42617。临时网关使用相同开发数据。基线和修复网关的 CLI SHA-256 分别为 `51220d59a9510b956bb5dc8c284a29473347e211d6c38d5bb0b513f6a3eaeb9c` 和 `eb00293ff446ff8605b0af0ed9fed586421ad4314172a77ea06f67b8c13861ce`。
- 连接、提供商、兼容模型、安装列表、预设及来源查询均为 HTTP 200、curl 0。项目已选中可推理的 OpenAI `chatgpt-token-sharing` 连接。提供商目录的 `gpt-6.2-sol` 为 active，兼容模型列表未列出该模型。内置 `acp-aionrs` 初始停用并继承 MCP。
- 安装列表初始返回 true，`session_model` 仍为 unsupported。首次安装 POST 返回 HTTP 400、curl 0，开发 CLI 旁缺少打包桥接。槽位 1 构建 `vw-acp --bin aionrs-acp` 成功，使用该桥接的冷安装请求在 30 秒时退出 28，未发布运行时。随后迁入正式实例已有的 0.2.11 v3 受管制品副本，源码、补丁、桥接及引擎摘要均与原构建回执或仓库契约一致。幂等安装 HTTP 200、curl 0、0.040367 秒，读回 Darwin arm64 和 `session_model=supported`。引擎及桥接 SHA-256 分别为 `99d62759a60c1f1d63e21f26d56343e4727c4506bd5b0cdcf5d0c0cd70f93a80` 和 `1441f1f2599d96b2622340d5e760d3017ec951a34384651565de2628a9757abb`。

### SSE、选模与落盘

- 首轮 HTTP 200、curl 0、1.514241 秒，一个 `chat.error`，首个断点为受管来源不可用，推理账本为零。受管安装复验沿用原会话，HTTP 200、curl 0、0.668867 秒，选模拒绝 Chat → Responses，仍为零推理。修复将 Darwin arm64 的受管 aionrs 接入现有官方 OpenAI Token Sharing 中继，保留账户、端点、会话和模型能力校验。
- 使用修复版重放原会话，HTTP 200、curl 0、3.521272 秒。aionrs 桥接在新建原生会话时拒绝继承的 MCP 启动配置，推理为零。将当前预设的 MCP 临时固定为空后再重放，HTTP 200、curl 0、2.132418 秒，仍报同一拒绝。源码确认已有会话应用创建时的默认配置快照。归档原会话并读回归档时间后，以临时配置开启替代会话，原提示与模型保持一致。
- 替代会话 HTTP 200、curl 0、57.133153 秒，SSE 有一个 `chat.done`、零个 `chat.error`。运行中读回 `acp-aionrs / aionrs`、`full_access=true`、`connected=true`、权限状态 `client_only`，以及 `session_model / openai/gpt-6.2-sol`。结束后连接已释放，模型绑定仍可重读。推理账本有 5 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。
- SSE 中 21 个工具调用均有配对的启动与成功完成事件。四个文件实际出现在原先为空的写入目录，文件时间与工具完成时段一致。原生 aionrs 的通用工具事件隐藏文件参数，证据使用落盘时间和文件摘要。

### 产物、定向验证与恢复

- 新增 `index.html`、`editor.js`、`vite.config.mjs`、`README.md`。静态核对模块入口、仓库内 Rue 源码别名、文本框输入触发的字素计数、同一 localStorage 键的保存与恢复，以及 README 的 Vite 命令和本地可执行文件。未运行页面、浏览器、页面构建、桌面构建或完整平台夹具。
- 槽位 1 串行运行 `python3 scripts/cargo_slot.py cargo build -p vw-acp --bin aionrs-acp` 和 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`，均退出 0。定向运行 `python3 scripts/cargo_slot.py cargo test -p llm-runtime --lib managed_chat_subscriptions_require_bound_official_responses` 和 `python3 scripts/cargo_slot.py cargo test -p model-transport --features test-support,tokio-util/rt --lib aionrs_subscription_replays_bound_responses_tool_history`，各命中 1 项并通过。目标和构建目录均使用当前检出的 `target/rust-slot-1` 绝对路径。
- Rue.js 普通文件摘要从 6137 项增至 6141 项。目标外 Git 状态一致，摘要差异只有 5 项 Git 忽略的 RustCodeGraph 运行文件。预设读回已停用并恢复 MCP 继承，项目连接与基线一致，受管制品保留。两个临时网关均退出 0 并释放监听，原开发网关继续运行。
- 原始证据保存在开发数据目录 `acp-aionrs-subscription.l0NurOMs/`，目录 0700，请求头 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#aionrs-回执openai-订阅)
