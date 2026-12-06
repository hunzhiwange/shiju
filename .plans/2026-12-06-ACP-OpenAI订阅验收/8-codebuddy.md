# 任务 8 CodeBuddy 订阅复验

先阅读 [公共执行规则](plan.md)。

批次 8。任务 7 已结束并恢复环境后执行。

状态：已阻塞

历史原请求来自 `162a7eb588` 的 `.plans/2026-11-10-ACP安装与编辑器验收/8-codebuddy.md`。本项使用 `ACP_AGENT=acp-codebuddy`、后端 `codebuddy` 和目标 `acpdemo/codebuddy/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/codebuddy/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `codebuddy` 受管安装、`acp-codebuddy` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/codebuddy/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 执行记录

- 2026-12-06 在原 Rue.js 工作区执行，目标目录起初不存在。复用 macOS ARM 开发网关 `127.0.0.1:42617`，PID 51321，二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`。项目已选中可推理的 `openai / chatgpt-token-sharing`。供应商目录的 `gpt-6.2-sol` 为 active，支持推理和工具，温度能力为 false。`/v1/models` 返回网关默认模型。
- 安装列表读回 `codebuddy=true`，受管安装检查 HTTP 200、curl 退出 0、0.035938 秒。安装报告确认已存在的受管运行时。核对开发实例使用的 v2 安装树，入口、包元数据和三个补丁文件的 SHA-256 均匹配合约。入口 `--version` 退出 0，读回 `2.179.3`，Node 为 Darwin arm64 v24.22.3。模型来源接口确认 Darwin arm64 支持 `session_model`。
- 临时启用 `acp-codebuddy`，读回确认仅该预设变化。新会话发送原提示，HTTP 200、curl 退出 0、1.494859 秒。SSE 记录 1 个 `chat.error`、0 个 `chat.done`、0 个工具事件。首个聊天断点在模型协议准入，网关返回「此 ACP 不支持所选连接的模型协议，请更换模型或连接」。
- 用同一会话、模型和原提示进行复验，HTTP 200、curl 退出 0、0.794461 秒，SSE 终态和工具事件计数与首轮一致。两次会话摘要、ACP 选项和同会话用量查询均为 HTTP 200。会话绑定读回 `acp-codebuddy / codebuddy`、`full_access=true`、`session_model`，`selected_model=null`、`connected=false`。两轮同会话订阅中继请求为 0。
- CodeBuddy 受管驱动使用 Chat Completions，订阅连接使用 Responses，实测符合 macOS 合同的协议拒绝预期。现有无状态桥无法回放带加密状态的 Responses 推理项。CodeBuddy 驱动还要求模型支持温度，当前订阅模型目录不具备该能力。本轮无可用的受管兼容路由。复验条件是提供兼容路由并验证跨工具续轮的推理状态、工具 ID 和 CodeBuddy 的温度约束，再用原会话提交原提示。 [macOS 合同](../../docs/dev/acp/model-connection-acceptance/macos/codebuddy.md) · [选模准入](../../crates/libs/llm-runtime/src/prompt.rs#L162) · [驱动约束](../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs#L7) · [推理回放](../../crates/libs/model-protocol/src/protocol_bridge_response.rs#L95)
- 两轮结束时 `acpdemo/codebuddy/` 均不存在，真实文件写入为 0，Rue.js 普通文件摘要和目录外 Git 状态一致。编辑器静态检查、页面行为检查及 Cargo 验证均未运行。
- 临时配置已恢复。两轮停用操作均为 HTTP 200，结束时预设显式保存为 `enabled=false`，有效预设列表、项目连接选择、受管安装列表和 ACP 模型来源均与基线一致。排序后供应商目录一致，网关模型列表仅生成时间变化。开发网关保持原 PID，保留原有受管 v2。原始证据和脱敏回执保存在开发数据目录下以 `acp-codebuddy-subscription.` 开头的私有目录，权限为 0700，请求头为 0600。

## 共享工作区复核

- CodeBuddy macOS 驱动对 Chat 和 Responses 上游适配器都固定发出 Chat。受管 v2 补丁仅涉及技能发现及 ACP 工具交互，没有接入 Responses。共享工作区的相关未提交改动针对 Copilot 入口和 Claude 的 Messages 中继，CodeBuddy 的协议规则保持原状。 [macOS 驱动断言](../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy_macos_tests.rs#L5) · [受管补丁](../../patches/acp-model-source/codebuddy/patch.json)
- 复核已有替代路径。Cursor 对订阅的转换按会话代理区分，现有 Chat 转换仍拒绝带加密状态的推理项。Claude 的签名推理块依赖 Messages 载体。Codex 的绑定在客户端从原生 Responses 开始，CodeBuddy 受管驱动无法直接采用。回环 Chat 夹具、Chat API key 和 `cli_local` 各自有不同的连接或模型来源合同，无法满足本项固定订阅验收。当前驱动还在启动前检查温度能力，实际订阅模型仍为 `temperature=false`。 [中继协议与订阅分支](../../crates/libs/model-transport/src/provider_transport.rs#L565) · [温度约束断言](../../crates/libs/llm-runtime/src/host_migration_21_tests/codebuddy.rs#L90)
- 本轮只读复核，网关 PID 和二进制摘要与实测一致。CodeBuddy 预设停用，未发现 CodeBuddy 进程，目标目录仍不存在。受管安装、订阅连接及模型来源均已读回，项目连接和模型来源与验收基线一致。本轮没有重复发送相同请求，前两轮原会话的拒绝仍是最近的执行结果。
- 保持已阻塞。复验需要受审的 CodeBuddy 受管版本或中继路由，能够绑定当前 OpenAI 订阅、按实际能力处理采样参数、跨工具续轮回放同一会话的推理状态和工具 ID，并保留现有取消及撤权约束。满足后用原会话重放原提示并收集 SSE、模型读回、订阅用量、工具写入和编辑器检查证据。
