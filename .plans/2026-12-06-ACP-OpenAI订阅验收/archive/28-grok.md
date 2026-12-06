# 任务 28 Grok Build 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 28。任务 27 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `1627ea63ee` 的 `.plans/2026-11-12-ACP缺失接入/27-Grok-Build-验收.md`。本项使用 `ACP_AGENT=acp-grok`、后端 `grok` 和目标 `acpdemo/grok/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/grok/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `grok` 受管安装、`acp-grok` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/grok/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。


## 2026-12-07 复验记录

### 网关、安装与首个断点

- 第 27 项已恢复环境。原 Rue.js 工作区的 `acpdemo/grok/` 初始不存在。共有开发网关监听 `127.0.0.1:42617`，PID 91344，映射仓库槽位 1 的开发二进制 inode 138477450。
- 连接、目录、模型、安装和能力接口均 HTTP 200、curl 0。读回 OpenAI `chatgpt-token-sharing` 已选用且可推理，`gpt-6.2-sol` 使用 `openai-responses`。内置 `acp-grok / grok` 初始停用，安装为 true，Darwin arm64 `session_model` 能力为 supported。
- 自有临时网关把已安装的受审原生 Grok Build 1.0.77（50ca579fa996）副本放在其 PATH 首位，入口为 `grok agent stdio`，SHA-256 为 `197c66a63e5ac46e07450b0ca21d141ce665050a412180f185dadfae1c7a5b2a`。用户环境的 Grok 默认入口保留原值。
- 首次请求 HTTP 200、curl 0、0.658878 秒，SSE 有 1 个 `chat.error`。会话已绑定 Grok 和 `full_access=true`，选模因 Chat → Responses 协议拒绝而为空。

### 修复与真实订阅复验

- 在受审 macOS ARM Grok 的选模和中继复用官方 Token Sharing 转换及加密推理历史。第一轮修复后，原会话读回指定模型，实际推理请求被网关以 422 拒绝，外层 HTTP 200、curl 0、5.265742 秒，SSE 有 1 个 `chat.error`。原生隔离探针确认 Grok 发送主请求推理强度、标题采样默认值及工具续轮模型标识。中继据此校验并转换字段。
- 原会话下一轮实际返回 Chat SSE 后，Grok 解码因缺少 `created` 停止，外层 HTTP 200、curl 0、6.478962 秒，SSE 有 1 个 `chat.error`。共享 Chat 转换器补齐同一流的创建时间字段。
- 最终构建经槽位 1 执行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`，退出 0。临时网关 PID 25220，监听 `127.0.0.1:55816`，二进制 SHA-256 为 `504e2fe9ea1a76a61284c91808fd13a8db9dd77e7952d430232297d359679756`。
- 修复后在原会话重放原提示，HTTP 200、curl 0、93.729371 秒。SSE 序号 1–130 连续，1 个 `chat.done`、0 个 `chat.error`，步骤以 `stop` 结束。摘要和选模接口确认 `acp-grok / grok`、`full_access=true` 和 `session_model / openai/gpt-6.2-sol`。
- 同会话中继账本在最终轮记录 8 次 OpenAI HTTP 200，请求和响应模型均为 `gpt-6.2-sol`，另有 2 条标记为取消且无上游 HTTP 状态的记录。

### 产物与环境恢复

- SSE 的两次完成写入逐一对应已落盘的 `index.html` 与 `README.md`。静态核对了本仓库 Rue 浏览器构建的导入路径与导出、纯文本输入、响应式字数、`localStorage` 保存和恢复，以及运行说明。内嵌 JavaScript 模块经 `node --input-type=module --check` 检查通过，未启动浏览器或运行页面构建。
- 普通文件摘要 6,103 → 6,104。目标外 Git 状态一致，摘要差异为四个 Git 忽略的 RustCodeGraph 运行文件。
- Grok 预设恢复停用，完整有效预设及项目连接选项读回与基线一致。自有网关均退出 0，共有开发网关未重启。
- 原始证据保存在本机私有目录 `~/.shiju-harness-dev/acp-grok-subscription.t41FY6JS/`，目录权限 0700，请求头文件 0600。

### 定向验证

- 经槽位 1 执行 `cargo test -j 1 -p llm-runtime --lib managed_glm_and_grok_subscriptions_require_bound_official_responses`，命中 1 项并通过。
- 经槽位 1 执行 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib grok_subscription_streams_bound_responses_and_replays_tool_history`，命中 1 项并通过，覆盖推理强度、标题默认采样、模型标识、加密推理回放、工具结果与取消。
- 经槽位 1 执行 `cargo test -j 1 -p model-protocol --lib model_protocol_023_native_streams_emit_unicode_before_verified_terminal`，命中 1 项并通过，校验分片时间及终态。
- 经槽位 1 执行 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_grok -- --ignored --exact --nocapture`，命中 1 项，退出 101。原生 Chat API key 场景遇到未预期的上游请求，组合夹具待回归。以相同二进制和隔离环境单独运行订阅负向子场景，命中 1 项并通过，确认缺少工具能力时在选模阶段拒绝，上游零请求。

[订阅回执](../../../docs/dev/acp/ACP验收.md#grok-build-回执openai-订阅)
