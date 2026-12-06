# 任务 32 Cortex Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 32。任务 31 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `9a9337e39b` 的 `.plans/2026-11-12-ACP缺失接入/31-Cortex-Code-验收.md`。本项使用 `ACP_AGENT=acp-cortex-code`、后端 `cortex-code` 和目标 `acpdemo/cortex-code/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/cortex-code/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `cortex-code` 受管安装、`acp-cortex-code` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/cortex-code/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 安装与首个断点

- 第 31 项已归档并恢复。共享开发网关监听 `127.0.0.1:42617`，PID 91344。复验另起回环开发网关，沿用原租户、授权、Rue.js 工作区和项目连接。连接读回 OpenAI `chatgpt-token-sharing`，已选中且可推理。`/v1/provider` 包含 `gpt-6.2-sol`，同范围 `/v1/models` 仅返回 ShiJu 默认模型。实际使用另以会话和中继账本核对。
- 初始内置 `acp-cortex-code / cortex-code` 停用，安装状态为 false。受管 v5 安装 HTTP 200、curl 0、25.226531 秒，重读 `installed=true` 和 `session_model=supported`。四个受管文件摘要匹配，版本回读 `Cortex Code v1.2.46`。
- 原请求 HTTP 200、curl 0、1.574890 秒，1 个 `chat.error`、0 个 `chat.done`，首个断点为绑定订阅的 Chat → Responses 选模准入。修复限于 Apple 芯片的已绑定 OpenAI Token Sharing，复用官方 Bearer Responses 中继及按调用 ID 回放工具结果。

### 会话与写入排障

- 原会话复跑两次分别耗时 6.219950 和 6.557422 秒，均 HTTP 200、curl 0、1 个 `chat.error`、0 个 `chat.done`。原生 ACP 报显式 MCP 发现失败。服务器冻结了原会话的预设配置，临时空 MCP 选择仅对新会话生效。归档原会话后，以空 MCP 启用当前预设，在替代会话重放原文。
- 两个替代会话各收到 1 个 `chat.done`、0 个 `chat.error`，HTTP 200、curl 0，耗时 13.796431 和 16.414786 秒。第一轮账本确认两条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。两轮均只调用读取工具，目标没有文件。第一替代会话尝试跨临时网关续用时，原生端无法恢复会话，HTTP 200、curl 0、5.772824 秒，1 个 `chat.error`。两次替代会话均已归档。
- 原生回环复现固定版在 GPT 模型下用 `apply_patch` 替换 `write` 和 `edit`，而受管工具清单只允许原生 `read`、`write`、`edit` 及获准的显式 MCP 工具。Darwin arm64 受管 v6 为本地中继保留原生 `write`、`edit`。三项合成回环核对通过，获批写入落盘、拒绝审批无文件、获批后仍无法写到限定目录之外。
- 槽位 1 的 `managed_chat_subscriptions_require_bound_official_responses`、`cortex_subscription_replays_bound_responses_tool_history` 和 `acp_bound_connection_fixture_contract` 各通过 1 项，分别覆盖绑定端点准入、Responses 工具续轮和网关夹具契约。未运行桌面编译或全仓回归。

### 最终复验

- 槽位 1 执行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`，退出 0，耗时 2 分 45 秒。开发网关二进制 SHA-256 为 `86af61d21148db068cbf8fed4bae493f17bc211430b71a3543936164a16dea62`。v6 通过安装 API 从固定版官方归档安装，HTTP 200、curl 0、24.294555 秒。安装状态和模型来源重读成功。四项受管制品均匹配摘要，`cortex-local` SHA-256 为 `2afa1e769621025531101f267b6081ccf597b8dc1123e56875e12c39338ab78b`。
- 原提示在新的 ACP 会话返回 HTTP 200、curl 0、64.167021 秒。SSE 有 1 个 `chat.done`、0 个 `chat.error`、45 个工具事件。三个不同编辑调用的完成事件与 `index.html`、`editor.tsx`、`README.md` 的实际落盘对应。运行中及结束后读回 `acp-cortex-code / cortex-code`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。运行中已连接，结束后连接释放。按中继会话标识查询账本得到 6 条 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`。
- 页面入口引用同目录 TSX。该模块用 Rue 的 `ref`、`computed` 和 `useApp`，由工作区 Vite 配置将 `@rue-js/rue` 指向仓库源码。核对了文本输入、空白排除、Unicode 码点计数、输入保存和加载草稿。README 给出运行命令和访问路径。TSX 已通过 Babel 语法解析。未启动页面、运行浏览器或构建页面。
- Rue.js 普通文件摘要排除 `.git`、`node_modules`、`target`，从 6112 项增至 6116 项。差异为目标内三个新增文件及五个 Git 忽略的 RustCodeGraph 运行文件。前后 Git 短状态一致，按文件列出三个目标产物。
- 预设恢复停用并继承 MCP，所有有效预设及订阅连接选择与基线一致。全局配置仍含等效 Cortex 停用覆写，另外读到非 ACP 的 WeCom 配置差异。本项 PATCH 仅调整 Cortex 预设。七个临时网关退出 0，端口关闭，共有开发网关继续监听。正式受管 v6 安装按验收范围保留。
- 原始请求、配置、SSE、会话读回、账本、构建日志与摘要保存在本机 0700 目录 `~/.shiju-harness-dev/acp-cortex-subscription.L88Fbmz3/`，请求头文件权限为 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#cortex-code-回执openai-订阅)
