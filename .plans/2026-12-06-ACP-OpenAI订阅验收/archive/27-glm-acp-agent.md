# 任务 27 GLM Agent 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 27。任务 26 已结束并恢复环境后执行。

状态：已完成

历史原请求来自 `308aff601b` 的 `.plans/2026-11-12-ACP缺失接入/26-GLM-Agent-验收.md`。本项使用 `ACP_AGENT=acp-glm-acp-agent`、后端 `glm-acp-agent` 和目标 `acpdemo/glm-acp-agent/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/glm-acp-agent/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。实际调用工具完成文件后简短回复即结束，不运行额外测试。
```

## 验收

1. 在开发网关核实 `glm-acp-agent` 受管安装、`acp-glm-acp-agent` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/glm-acp-agent/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 2026-12-07 复验记录

### 网关、受管安装与首个断点

- 第 26 项已归档并恢复环境。本项使用原 Rue.js 工作区，开始时 `acpdemo/glm-acp-agent/` 不存在。共有开发网关监听 `127.0.0.1:42617`，PID 91344，映射槽位 1 的 inode 138477450，运行日志为 `target/rust-slot-1/dev-run/task-history-gateway.log`。
- 提供商连接、目录及通用模型列表均 HTTP 200、curl 0。已选用的 OpenAI `chatgpt-token-sharing` 连接可推理，提供商目录确认 `gpt-6.2-sol` 使用 `openai-responses`。基线为内置 `acp-glm-acp-agent / glm-acp-agent`，预设停用且继承 MCP。
- 首次请求 HTTP 200、curl 0、0.646454 秒，SSE 有 1 个 `chat.error`。安装列表为 true，但能力接口报告 `session_model=unsupported_cli`。会话摘要确认 GLM 绑定与 `full_access=true`，选定模型为空。
- 通过受管安装接口恢复正式入口，HTTP 200、curl 0、1.011226 秒。安装读回 true，能力读回 Darwin arm64、1.17.1、`session_model=supported`。核对 v3 安装目录下全部六个合同摘要，入口 SHA-256 为 `d0d9237bffcbd5017a0085aa3c4625c29e2b750f87c358fa9c455d3cd4cdbd98`。
- 原会话第一次复验 HTTP 200、curl 0、0.607786 秒，SSE 有 1 个 `chat.error`。首次通过安装门控后，选模因 Chat → Responses 协议不匹配而拒绝。

### 修复、SSE 与订阅读回

- 为 macOS ARM 的受管 GLM 接入已绑定的官方 OpenAI Token Sharing 中继，复用流式 Chat → Responses 转换、加密推理项回放和连接修订隔离。保留模型工具能力、受管安装及端点校验。
- 经槽位 1 运行 `python3 scripts/cargo_slot.py cargo build -p vw-cli --bin shiju`，退出 0。临时网关 PID 16132，监听 `127.0.0.1:65425`，二进制 SHA-256 为 `1a3cb0ece95cee906d824668d58d5f3e088a2754b0c86c1981432eb08994d0b8`。
- 修复后以原提示在原会话复验，HTTP 200、curl 0、75.209485 秒。SSE 序号 1–81 连续，1 个 `chat.done`、0 个 `chat.error`，步骤以 `stop` 结束。摘要确认 `acp-glm-acp-agent / glm-acp-agent` 和 `full_access=true`。运行中 `connected=true`，结束后为 false，前后均读回 `session_model / openai/gpt-6.2-sol`。同会话中继账本记录 12 次 OpenAI HTTP 200，请求与响应模型均为 `gpt-6.2-sol`。

### 实际写入与环境恢复

- 四个完成写入事件与落盘文件逐一对应，分别是 `index.html`、`main.tsx`、`vite.config.mts` 和 `README.md`。静态核对了本仓库 Rue 源码别名、纯文本输入、实时统计非空白字素、`localStorage` 保存与初始化恢复，以及运行说明。未启动页面、浏览器或页面构建。
- 普通文件摘要 6,099 → 6,104。目录外 Git 状态一致，摘要差异仅为五个已忽略的 RustCodeGraph 数据库及进程文件。
- GLM 预设恢复停用并继承 MCP，连接与预设的有效读回均等于基线，受管安装保留。临时网关退出 0，端口已释放，共有网关进程未重启。
- 原始证据保存在本机私有目录 `~/.shiju-harness-dev/acp-glm-subscription.u0p4MLz8/`，目录权限 0700，请求头文件 0600。

### 定向验证

- 经槽位 1 运行 `cargo test -j 1 -p model-transport --features test-support,tokio-util/rt --lib glm_subscription_streams_bound_responses_and_replays_tool_history`，命中 1 项并通过，覆盖 GLM 流式 Chat 请求、加密推理回放、工具结果、取消与连接修订隔离。
- 经槽位 1 运行 `cargo test -j 1 -p llm-runtime --lib managed_glm_subscription_requires_bound_official_responses`，命中 1 项并通过，覆盖平台、官方端点及已绑定连接准入。

- 经槽位 1 运行 `cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_glm_acp_agent -- --ignored --exact --nocapture`，命中 1 项、两个隔离场景，退出 0。原生 Chat 账密正确，4 次推理请求覆盖两轮完成和一次取消，撤权验证通过。无工具能力的订阅模型在选模阶段拒绝，上游 0 请求。

[订阅回执](../../../docs/dev/acp/ACP验收.md#glm-agent-回执openai-订阅)
