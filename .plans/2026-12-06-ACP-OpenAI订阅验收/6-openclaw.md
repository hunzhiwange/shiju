# 任务 6 OpenClaw 订阅复验

先阅读 [公共执行规则](plan.md)。

批次 6。任务 5 已结束并恢复环境后执行。

状态：已阻塞

历史原请求来自 `6645b3dcd4` 的 `.plans/2026-11-10-ACP安装与编辑器验收/6-openclaw.md`。本项使用 `ACP_AGENT=acp-openclaw`、后端 `openclaw` 和目标 `acpdemo/openclaw/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/openclaw/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `openclaw` 受管安装、`acp-openclaw` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/openclaw/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 执行记录

- 2026-12-06 复用 macOS ARM 开发网关 `127.0.0.1:42617`，PID 51321，二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`。使用原 Rue.js 工作区，目标目录起始不存在。安装列表和预设接口确认 `openclaw` 已安装、`acp-openclaw` 已启用。检查了本机受管 v1 入口，版本命令退出 0、输出 `OpenClaw 2026.10.10 (7dc3350)`，入口 SHA-256 为 `469e60c9f60b615ff71c985a54238ee532a8f949866d76aebe7d6e4bc7219902`。模型来源接口报告 `session_model` 可用，已审查版本为 `2026.10.10`。
- 项目已选中可推理的 `openai / chatgpt-token-sharing`，`/v1/provider` 列出 `gpt-6.2-sol`，`/v1/models` 返回网关默认模型。在新 ACP 会话发送原提示，HTTP 200、curl 退出 0、0.726605 秒。SSE 有 1 个 `chat.error`、0 个 `chat.done`，首个断点为模型协议准入，原错误为「此 ACP 不支持所选连接的模型协议，请更换模型或连接」。
- 会话摘要、ACP 选项和用量查询均返回 HTTP 200。读回 `acp-openclaw / openclaw`、`full_access=true`、`session_model`、`selected_model=null`、`connected=false`。同会话中继请求和成功工具写入均为 0。
- OpenClaw 发起 Chat 请求，选中的订阅连接使用 Responses。生产准入没有为 OpenClaw 授权 Chat → Responses 转换，实测符合 macOS 合同的拒绝预期。升级同协议的受管入口无法解决该拒绝。本轮未调整准入、重装或重试。受审绑定路径可用后，沿用原会话和固定订阅模型重放原提示，核对绑定读回、实际订阅推理、工具写入、SSE 终态和编辑器产物。 [macOS 准入记录](../../docs/dev/acp/model-connection-acceptance/macos/openclaw.md) · [生产准入](../../crates/libs/llm-runtime/src/prompt.rs#L162)
- 目标目录结束时仍不存在，产物静态检查和页面行为检查均未执行。目录外 Git 状态与普通文件摘要一致。连接选择、ACP 预设、安装列表及模型来源读回均与基线一致，无临时配置需要恢复。未重启网关或运行 Cargo 验证。
- 脱敏回执和原始证据保存在本机开发数据目录下以 `acp-openclaw-subscription.` 开头的私有目录，目录权限为 `0700`，请求头权限为 `0600`。

## 阻塞恢复复核

- 共享工作区中的订阅逻辑仍未给 OpenClaw 放行。现有 Chat → Responses 中继在订阅下支持文本、工具和流式输出。该无状态转换拒绝带可重放推理状态的 Responses 项。实际目录中的 `gpt-6.2-sol` 启用了推理，且未公开 `none` 档位。只把 OpenClaw 加进 Cursor 的准入分支，无法证明固定模型的工具续轮能保留推理状态。 [订阅传输](../../crates/libs/model-transport/src/provider_transport.rs#L577) · [推理响应转换](../../crates/libs/model-protocol/src/protocol_bridge_response.rs#L95)
- 本机受管包包含原生 `openai-responses` 实现。当前 ShiJu 驱动固定使用 `openai-completions`，macOS 夹具明确要求 OpenClaw 在订阅连接上拒绝。原生 Responses 是保留推理状态的候选路径，需要先批准并更新受管路由合同，再验证短期中继绑定、工具结果续接、取消和撤权。升级同协议入口、使用 `cli_local`、换 API key 或换 ACP 均无法提供原验收指定的会话与订阅组合。 [受管驱动](../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs#L125) · [macOS 夹具](../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/openclaw.json#L95)
- 在同一网关和同一 ACP 会话重放原提示，HTTP 200、curl 退出 0、0.667439 秒，仍在选模阶段返回原协议拒绝。SSE 有 1 个 `chat.error`、0 个 `chat.done`。读回 `session_model`、`selected_model=null`、`connected=false`，同会话中继请求及成功工具写入均为 0。未生成编辑器，未执行产物静态检查、页面检查或 Cargo 验证。
- 复验前后连接选择、ACP 预设、安装状态、模型来源以及订阅模型目录一致。Rue.js 文件摘要和 Git 状态一致，目标目录仍不存在。未修改临时配置或重启开发网关，复验结束未发现 OpenClaw 进程。追加证据保存在同一私有目录的 `recovery.` 子目录。
- 等受审 OpenClaw 订阅路由可用后，在原会话使用 `session_model / openai/gpt-6.2-sol` 重放原提示。验收要求订阅模型读回、实际中继推理、至少一次工具写入及结果续接、1 个 `chat.done`、0 个 `chat.error`，随后核对编辑器、运行说明和目录外差异。
