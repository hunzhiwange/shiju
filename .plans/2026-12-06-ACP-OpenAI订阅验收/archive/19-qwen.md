# 任务 19 Qwen Code 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 19。任务 18 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/19-qwen.md`。本项使用 `ACP_AGENT=acp-qwen`、后端 `qwen` 和目标 `acpdemo/qwen/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/qwen/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `qwen` 受管安装、`acp-qwen` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/qwen/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 网关与首个断点

- 第 18 项已归档。Rue.js 原工作区的 `acpdemo/qwen/` 起初不存在。共享开发网关 PID 58890 监听 42617。项目已选中可推理的 `openai / chatgpt-token-sharing`。`/v1/provider` 列出 `gpt-6.2-sol`，默认 `/v1/models` 未列出。仅临时启用停用的 `acp-qwen`，预设读回成功。
- `qwen` 受管安装起初为 true，安装入口返回 HTTP 200、curl 0。核对 `@qwen-code/qwen-code@0.26.7`、`qwen-0.26.7-model-source-v2`、`node_modules/.bin/qwen --acp` 及六个文件的合同 SHA-256。`session_model` 能力查询报告已受审 Darwin arm64 和版本 0.26.7。
- 原提示返回 HTTP 200、curl 0、1.667279 秒，SSE 有 1 个 `chat.error`。首个断点是选模拒绝 Chat → Responses，零工具写入和零中继记录。原会话读回 `acp-qwen / qwen`、`full_access=true`，尚无 `selected_model`。
- 为 macOS ARM 的受管 Qwen 接通已绑定的官方 OpenAI Token Sharing，复用按连接修订隔离的工具历史和加密推理回放。在隔离网关将原提示发回原会话，HTTP 200、curl 0、192.147153 秒。读回固定 `session_model / openai/gpt-6.2-sol`。22 条中继有 6 条成功、16 条失败。网关记录非流式请求被订阅路由以 422 拒绝，该轮最终为 1 个 `chat.error`，细节为 `terminated`，零文件写入。

## 最终复验

- 非流式 Chat 请求复用订阅 Responses 流缓冲，向 Qwen 返回 JSON。再次在原会话重放原提示，HTTP 200、curl 0、183.428540 秒，SSE 含 1 个 `chat.done`、0 个 `chat.error`。会话读回 `acp-qwen / qwen`、`full_access=true` 和 `session_model / openai/gpt-6.2-sol`。OpenAI 中继账本有 15 条 HTTP 200 成功，请求和响应模型均为 `gpt-6.2-sol`。另有 2 条取消、1 条 HTTP 200 后的流失败。
- 工具实际写入 `acpdemo/qwen/` 下的 `index.html`、`editor.js`、`serve.mjs`、`README.md` 和 `editor.test.mjs`。静态检查核对了入口、README 启动命令、本仓库 Rue 浏览器模块映射、`textarea`、Rue `ref/effect`、`Intl.Segmenter` 计数和 `localStorage` 保存恢复。Node v24.22.3 语法检查通过。
- Qwen 运行 `node --test acpdemo/qwen/editor.test.mjs`，本地 Chrome 实际通过 2 项，覆盖输入计数、保留原文、刷新恢复、清空和存储不可用时的编辑反馈。
- 普通文件摘要 6,069 → 6,075 项。目标目录外 Git 状态一致，普通文件差异为 5 个受忽略的 RustCodeGraph 运行文件。

## 网关验证与环境恢复

- 通过槽位入口串行编译。槽位 1 的 `CARGO_TARGET_DIR` 与 `CARGO_BUILD_BUILD_DIR` 均为当前检出的 `target/rust-slot-1`。两次 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju` 均退出 0，最终隔离网关二进制 SHA-256 为 `d5e8d64b7aadb918eb652e04f5923d736073f0fba8b39e68ad185dfd345a9f4f`。
- `cargo test -j 1 -p llm-runtime --lib managed_qwen_subscription_requires_bound_official_responses` 实际通过 1 项，退出 0。`cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib qwen_subscription_replays_bound_responses_tool_history` 在流缓冲修复后实际通过 1 项，退出 0。
- 定向原生目标 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_qwen -- --ignored --exact --nocapture` 编译成功，初版夹具未通过结构验证。修正后直接复验目标，原生 Chat API key 分支在请求字段比对失败，退出 101。试验性的原生订阅回环分支遇到额外的上游请求，最终夹具保留 Chat 原生分支和 Responses 型 API key 拒绝。单独执行后者通过 1 项，退出 0，推理零请求。真实订阅取证以原会话和中继账本为准。未执行 Intel 夹具。
- 删除预设覆写返回 HTTP 400。显式停用返回 HTTP 200，有效 Qwen 预设与基线相同，保留停用覆写和现有受管安装。项目订阅连接与基线完全一致。收尾时共享网关仍监听 42617，进程已从 PID 58890 更替为 31242，其他预设中 `shiju-native.allowed_tools` 有变化，本项未写入该字段。两次隔离网关均退出 0，临时监听已关闭。
- 原始证据存放于开发数据目录下的 `acp-qwen-subscription.TdTszs3Y`，目录权限 0700，请求头权限 0600。 [订阅回执](../../../docs/dev/acp/ACP验收.md#qwen-code-回执openai-订阅)
