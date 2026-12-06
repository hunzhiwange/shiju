# 任务 36 Poolside 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 36。任务 35 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `f3a90eef41` 的 `.plans/2026-11-12-ACP缺失接入/36-Poolside-验收.md`。本项使用 `ACP_AGENT=acp-poolside`、后端 `poolside` 和目标 `acpdemo/poolside/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/poolside/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `poolside` 受管安装、`acp-poolside` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/poolside/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 受管安装与订阅选模

- 第 35 项已归档并恢复。使用原 Rue.js 工作区，目标目录初始不存在。共享开发网关 PID 91344 监听 42617，进程对应槽位 1 的旧二进制，启动摘要 `75cdc702d6983cac494394c811e36463fadb0c654af31f238d986d9e20c2e6a2`。项目已选中可推理的 OpenAI `chatgpt-token-sharing`，提供商目录中 `gpt-6.2-sol` 为 active。默认模型接口未列出该模型。
- 内置预设 `acp-poolside / poolside` 初始停用并继承 MCP。受管安装 HTTP 200、curl 0、3.148619 秒，安装状态由 false 变为 true，受审入口 `poolside-1.0.16-model-source-v3/pool acp`。原生版本命令返回 1.0.16，四个受管文件均匹配安装合同摘要。能力读回 `session_model=supported`。

### 会话、推理与写入

- 原提示首轮 HTTP 200、curl 0、0.639011 秒，SSE 一个 `chat.error`，在 ACP 启动前拒绝 Chat → Responses 选模。网关仅对 macOS ARM 上的受管 Poolside 开放已绑定的官方 OpenAI Token Sharing Chat → Responses 路由。
- 开放路由后，原会话两次在继承 MCP 的初始化阶段失败，记录为 3.543836 秒和 2.233875 秒。仅本预设临时使用空 MCP 列表，原会话仍无法初始化，归档并读回后按原提示新建。
- 替代轮可读回指定模型，但首个 Chat 请求返回 422。受审本机探针捕获了 Poolside 在文本块和函数工具定义上的 `cache_control: {"type":"ephemeral"}`，包括关联调用 ID 的工具结果文本。中继仅在该订阅路由去除固定提示并拒绝其他值。两次缓存修复间的重新连接均优先复用原会话，Poolside 在 `session/set_config_option` 失败后归档并重新读取状态，再原样发起替代会话。失败的两个新会话各有三条本地 422，均未写入目标。两次模型设置失败轮分别为 3.485054 秒和 3.487729 秒。
- 最终 HTTP 200、curl 0、62.647845 秒，SSE 一个 `chat.done`、零个 `chat.error`。订阅账本五条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。运行中读回 `acp-poolside / poolside`、`full_access=true`、`connected=true`、`client_only` 和 `session_model / openai/gpt-6.2-sol`。连接释放后模型绑定仍可读回。
- 两条已完成的原生 `edit` 对应 `acpdemo/poolside/index.html` 和 `README.md`。静态确认 import map 解析到本仓库浏览器构建，实际导出 `computed`、`effect`、`ref`。页面用 `textarea` 监听纯文本输入，按字素簇实时计数，启动时读 `localStorage`，输入时保存。说明文档给出从仓库根目录启动本地 HTTP 服务的步骤。页面运行、浏览器和页面构建均未执行。

### 定向验证与恢复

- 使用 `python3 scripts/cargo_slot.py` 在槽位 1 串行运行 `cargo build -p vw-cli --bin shiju`，构建退出 0。最终二进制 SHA-256 为 `8f391f75516e2a9ae8927e7f9b02eb198b37848205ecbeca489a55eb72c5c476`，缓存目录与构建目录均为本检出的 `target/rust-slot-1`。
- `cargo test -p llm-runtime --lib managed_chat_subscriptions_require_bound_official_responses` 与 `cargo test -p model-transport --features test-support,tokio-util/rt --lib poolside_subscription_replays_bound_responses_tool_history` 各命中 1 项并通过。中继测试最初零命中，后来仅启用 `test-support` 时缺少 `tokio-util/rt`，补齐已有特性后通过。未运行原生组合夹具、桌面构建或全仓验证。
- 前后 Rue.js 普通文件摘要 6122 → 6125 项。两个文件写入目标，目录外仅 Git 忽略的 RustCodeGraph 日志变化和 PID 文件新增。目录外 Git 状态一致。
- 有效预设恢复停用及继承 MCP，项目连接与安装状态回到基线。配置存储留下等效的显式停用覆写，另观察到本轮未直接修改的 `channels_config` 差异。三个临时网关均退出 0，移除经确认的三个已退出 Poolside 容器，原共享网关仍监听。
- 原始证据在开发数据目录下的 `acp-poolside-subscription.5nZBxtzV/`，目录权限 0700，请求头权限 0600。工作区产物留在 Rue.js。

[订阅回执](../../../docs/dev/acp/ACP验收.md#poolside-回执openai-订阅)
