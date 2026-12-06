# 任务 30 siGit Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 30。任务 29 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `308aff601b` 的 `.plans/2026-11-12-ACP缺失接入/29-siGit-Code-验收.md`。本项使用 `ACP_AGENT=acp-sigit`、后端 `sigit` 和目标 `acpdemo/sigit/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/sigit/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `sigit` 受管安装、`acp-sigit` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/sigit/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 脱敏回执

### 网关和受管安装

- 第 29 项已记录环境恢复。使用原 Rue.js 工作区，目标目录初始不存在。共有 macOS ARM 开发网关监听 `127.0.0.1:42617`，PID 91344，映射槽位 1 的二进制 inode 138477450。
- 连接、提供者、模型、安装、预设及模型来源接口均为 HTTP 200、curl 0。项目已选用可推理的 OpenAI `chatgpt-token-sharing`，提供者目录列出 `gpt-6.2-sol` 和 `openai-responses`。安装读回为 true，`acp-sigit` 初始停用，Darwin arm64 的 `session_model` 能力为 supported。
- 实际启动入口为受管 siGit 1.7.10 v4。二进制 SHA-256 为 `9381eca2774fd80e1439b0f0e5bccd7a7c925ae25ffd82a235e2206731d57afd`，与本机收据一致。收据中的源码和补丁摘要与受管合同一致，二进制摘要与历史原生夹具固定值不同。

### 首个断点与订阅复验

- 首轮 HTTP 200、curl 0、0.811840 秒，SSE 有 1 个 `chat.error`、0 个 `chat.done`。会话已绑定 `acp-sigit / sigit` 和 `full_access=true`，选模因 Chat 与 Responses 协议不匹配而失败。
- 在 Darwin arm64 的受管路径接通已绑定的官方 OpenAI Token Sharing，复用 Chat 到 Responses 转换和加密推理回放。原会话重放 HTTP 200、curl 0、4.265375 秒，原生 ACP 初始化拒绝继承的 MCP 配置。仅为 siGit 预设临时选择空 MCP 清单后，原会话仍保留已固化的 MCP 配置，复验 HTTP 200、curl 0、2.732802 秒，仍有 1 个 `chat.error`、0 个 `chat.done`。归档原会话成功，HTTP 200。
- 替代会话用原提示，HTTP 200、curl 0、69.270244 秒，SSE 有 1 个 `chat.done`、0 个 `chat.error`、62 个工具事件。会话读回 `acp-sigit / sigit`、`full_access=true`、`session_model / openai/gpt-6.2-sol`。按中继的复合会话标识核对，7 条 OpenAI HTTP 200 的请求与响应模型均为 `gpt-6.2-sol`。

### 产物、验证和恢复

- 五次已完成写入与五个落盘文件一一匹配，包含页面、Rue TSX、Vite 配置、运行脚本和说明。静态核对了本仓库 Rue 源码别名、纯文本输入、实时字数、草稿保存与恢复。Vite 配置语法与 TSX 无输出语法检查通过，未运行页面、浏览器或生产构建。
- Rue.js 普通文件摘要 6,103 → 6,111。目标外 Git 状态一致，目标外摘要差异为五个 Git 忽略的 RustCodeGraph 运行文件。
- 槽位 1 两个缓存路径均为 `target/rust-slot-1` 的绝对路径。执行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`，退出 0，开发二进制 SHA-256 为 `2f4bec986578f5be941b634089036204ca0e99a4f0d1c13e45d3e42864b7e76e`。
- 通过槽位入口执行 `cargo test -j 1 -p llm-runtime --lib managed_glm_grok_and_sigit_subscriptions_require_bound_official_responses` 与 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib sigit_subscription_replays_bound_responses_tool_history`，各命中 1 项并通过。原生组合夹具、Intel 原生对照和桌面编译未运行。
- siGit 恢复停用并继承 MCP，所有有效预设、项目连接与安装状态和基线一致。网关 API 拒绝删除内置预设，配置中保留与默认值相同的显式停用记录。临时网关已退出并释放端口，共有网关未重启。
- 原始证据保存在本机私有目录 `~/.shiju-harness-dev/acp-sigit-subscription.XoBVTuqz/`，目录权限 0700，请求头权限 0600。

[订阅回执](../../../docs/dev/acp/ACP验收.md#sigit-code-回执openai-订阅)
