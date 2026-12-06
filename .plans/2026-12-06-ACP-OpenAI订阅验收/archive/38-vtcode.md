# 任务 38 VT Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 38。任务 37 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `f3a90eef41` 的 `.plans/2026-11-12-ACP缺失接入/38-VT-Code-验收.md`。本项使用 `ACP_AGENT=acp-vtcode`、后端 `vtcode` 和目标 `acpdemo/vtcode/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/vtcode/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `vtcode` 受管安装、`acp-vtcode` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/vtcode/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 受管安装与选模

- 第 37 项已归档并恢复。复用原 Rue.js 工作区，首次基线时目标目录不存在。复验前预建空目录，将临时网关的 VT Code 写入范围限定到该目录。原开发网关 PID 91344 持续监听回环 42617，修复版网关另用回环端口。
- 连接、提供商、模型、受管安装、预设和来源 GET 均为 HTTP 200、curl 0。项目已选中可推理的 OpenAI `chatgpt-token-sharing`，提供商目录中的 `gpt-6.2-sol` 为 active。兼容模型列表未列出该模型。预设基线停用，后端为 `vtcode`，继承 MCP。来源接口确认 Darwin arm64、0.183.0 支持 `session_model`。
- 受管 0.183.0 v1 已安装，入口为 `vtcode-0.183.0-model-source-v1/vtcode acp`，版本命令退出 0，显示 `0.183.0+4fd8e47a885c`。入口 SHA-256 为 `88cbc99b8aac0c3a9b8596976c610026aebef14d89f9943735c38016a44919a4`，与官方原版合约一致。受管安装接口 HTTP 200、curl 0、0.017055 秒，读回仍为 v1。本轮使用 v1 的受管会话模型和原生编辑工具。

### 失败边界与复验

- 基线原提示 HTTP 200、curl 0、0.641096 秒。SSE 一个 `chat.error`，选模拒绝 Chat → Responses，推理记录为零。修复将 macOS ARM 上已绑定的官方 OpenAI Token Sharing 接到 Responses。非流式 VT Code 客户端在上游流完成后收到 Chat JSON。
- 首次修复后复用原会话，HTTP 200、curl 0、3.324469 秒。绑定环境拒绝受管预设提供的两个固定 ACP 开关。修复将该确切开关对交由受审的 macOS 启动器设置。仍继承 MCP 的原会话需要补丁制品，两次复用分别耗时 3.135503 和 1.826946 秒，均 HTTP 200、curl 0、`chat.error`。归档并读回原会话，以固定空 MCP 列表创建替代会话。
- 替代会话进入原生初始化，但 VT Code 拒绝名为 `openai` 的自定义提供商，HTTP 200、curl 0、2.713547 秒。合成回环探针使用私有配置复现启动拒绝，改用 `shiju-relay` 后完成握手和模型调用。随后真实会话选模成功，首个 Chat 请求在中继返回 422，HTTP 200、curl 0、4.959128 秒。
- 原生合成回环探针捕获首轮和工具回放，确认请求非流式，工具定义同时携带等值的平面字段与 `function` 对象。修复在绑定订阅路由校验并移除三项重复字段。重启修复版网关后，原生进程无法恢复已结束的会话，复用请求 HTTP 200、curl 0、4.109612 秒，SSE 一个 `chat.error`。归档并读回后，用原提示新建会话。
- 最终 HTTP 200、curl 0、47.963968 秒，SSE 一个 `chat.done`、零个 `chat.error`，共 39 个工具更新。执行期间读回 `acp-vtcode / vtcode`、`full_access=true`、`connected=true` 与 `session_model / openai/gpt-6.2-sol`。结束后连接释放，选模仍可读回。同会话中继账本为五条成功的 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。

### 产物、定向验证与恢复

- 一个完成的原生补丁工具调用写入 `acpdemo/vtcode/index.html` 和 `README.md`。静态核对 import map 指向本仓库浏览器构建，确认 `ref` 和 `watchEffect` 导出。页面使用 `textarea`，按非空白字素实时计数，输入时保存 `localStorage`，同地址刷新时读回。说明包含静态服务器命令、访问路径和浏览器要求。未启动页面、浏览器、页面构建或桌面构建。
- 用 `scripts/cargo_slot.py` 在槽位 1 串行执行四轮 `cargo build -p vw-cli --bin shiju`，均退出 0。构建和目标目录均为当前检出的 `target/rust-slot-1` 绝对路径。最终网关 SHA-256 为 `b4f3c6c3935d74b0626334ee6bb30e836a64f88d434c8e309c9e4d324a89a0c7`。
- 定向通过 `cargo test -p llm-runtime --lib managed_chat_subscriptions_require_bound_official_responses` 和 `cargo test -p model-transport --features test-support,tokio-util/rt --lib vtcode_subscription_buffers_responses_and_replays_tool_history`，各命中一项，均退出 0。后者核对非流式 JSON、工具结果同 ID 回放、重复字段不一致时零上游请求，以及取消和撤权。未执行整套原生平台夹具。
- Rue.js 普通文件由 6127 项增至 6129 项，目标外 Git 状态相同，普通文件变动仅为 Git 忽略的两个 RustCodeGraph 运行文件。有效预设恢复停用与继承 MCP，项目连接、安装状态和来源能力均与基线一致。配置存储保留等效的显式停用覆写，读回另有本轮未直接编辑的 `channels_config` 差异。四个临时网关均退出 0。
- 脱敏记录所据原始证据存于本机开发数据目录 `acp-vtcode-subscription.LBh0ctKT/`，目录 0700、请求头 0600。编辑器保留在原 Rue.js 工作区。

[订阅回执](../../../docs/dev/acp/ACP验收.md#vt-code-回执openai-订阅)
