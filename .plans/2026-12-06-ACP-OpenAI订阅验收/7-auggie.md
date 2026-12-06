# 任务 7 Auggie CLI 订阅复验

先阅读 [公共执行规则](plan.md)。

批次 7。任务 6 已结束并恢复环境后执行。

状态：已阻塞

历史原请求来自 `aaad90ae55` 的 `.plans/2026-11-10-ACP安装与编辑器验收/7-auggie.md`。本项使用 `ACP_AGENT=acp-auggie`、后端 `auggie` 和目标 `acpdemo/auggie/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/auggie/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `auggie` 受管安装、`acp-auggie` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/auggie/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 执行记录

- 2026-12-06 复用 macOS ARM 开发网关 `127.0.0.1:42617`，PID 51321，网关二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`。在原 Rue.js 工作区运行，目标目录起始不存在。项目已选中 `openai / chatgpt-token-sharing`，标记可推理。`/v1/provider` 列出启用推理的 `gpt-6.2-sol`。`/v1/models` 返回网关默认模型。
- 安装列表起初报告已安装，受管 v1 的模型来源接口却报告 `session_model` 不可用。受管安装接口返回 HTTP 200、curl 退出 0、0.711019 秒。安装后模型来源报告支持 `session_model`，受管 v2 的版本命令退出 0，读回 `0.37.1 (commit e8d38687)`。入口及模型桥的 SHA-256 均与合同一致。
- 临时启用 `acp-auggie`，读回确认只有该预设的启用状态变化。在独立会话发送原提示，HTTP 200、curl 退出 0、1.535496 秒。SSE 记录 1 个 `chat.error`、0 个 `chat.done` 和 0 个工具事件。首个聊天断点发生在模型协议准入，网关返回「此 ACP 不支持所选连接的模型协议，请更换模型或连接」。
- 会话摘要、ACP 选项和同会话用量查询均返回 HTTP 200。绑定读回为 `acp-auggie / auggie`、`full_access=true`、`session_model`，`selected_model=null`、`connected=false`。订阅中继请求和文件写入均为 0。
- Auggie 受管桥使用 Chat Completions，选中的订阅连接使用 Responses。现有生产准入对 Auggie 要求原生协议匹配，实测符合 macOS 合同的拒绝预期。现有无状态 Chat 转换拒绝可重放的 Responses 推理项。恢复需要受审的 Auggie 订阅路由保留工具续轮所需状态，再用原会话、固定模型和原提示复验。 [macOS 准入合同](../../docs/dev/acp/model-connection-acceptance/macos/auggie.md) · [生产协议准入](../../crates/libs/llm-runtime/src/prompt.rs#L162) · [推理项转换](../../crates/libs/model-protocol/src/protocol_bridge_response.rs#L95)
- 目标目录结束时仍不存在，Rue.js 普通文件摘要和目录外 Git 状态一致。未执行编辑器静态或页面行为检查，未运行 Cargo 验证。网关未重启，保留安装的受管 v2。
- 预设恢复为停用，预设列表、连接选择、安装列表和订阅模型目录读回与基线一致。删除原先隐式的内置预设覆盖被配置接口拒绝，按接口恢复为显式 `enabled=false`。本机私有证据和脱敏回执存于开发数据目录中以 `acp-auggie-subscription.` 开头的私有目录，目录权限 0700，请求头权限 0600。

## 阻塞恢复复核

- 核对共享工作区后，同一受管 v2 仍只向会话中继发出 Chat Completions。其历史转换只接收明文推理节点，遇到带加密推理状态的节点会拒绝。现有 Cursor 的 Chat 转换依赖无状态桥，无法安全重放该订阅模型的推理状态。Claude 的桥通过 Messages 的签名推理块进出，Auggie 的 Chat 协议无法直接复用这套载体。当前共享的两处相关修改分别处理 Copilot 入口和 Claude 中继观测，均未改变 Auggie 的准入。 [Auggie 模型桥](../../patches/acp-model-source/auggie/session-model.mjs#L54) · [Claude 推理块转换](../../crates/libs/model-protocol/src/messages_responses_result.rs#L12) · [绑定准入](../../crates/libs/llm-runtime/src/prompt.rs#L162)
- 受管安装和模型目录均已排除为本轮断点。项目只有一个选中的可推理 OpenAI 订阅连接，模型读回启用了推理和工具。API key 可以走已有的 Chat 合同，`cli_local` 可以走原生供应商配置，两条路径都无法验证指定的 OpenAI 订阅和会话绑定。切换适配器或手工生成编辑器也无法提供 Auggie 的工具写入证据。
- 用原会话、固定模型和原提示复验，HTTP 200、curl 退出 0、0.617615 秒。SSE 仍为 1 个 `chat.error`、0 个 `chat.done` 和 0 个工具事件。会话读回 `session_model`、`selected_model=null`、`connected=false`。同会话中继请求为 0，目标目录仍不存在。编辑器静态和页面检查未运行。
- 临时启用和恢复停用均返回 HTTP 200。恢复后预设、项目连接、安装列表和模型来源均与本轮基线一致，Rue.js 文件摘要和目录外 Git 状态一致。网关仍由原进程监听，复验结束未发现 Auggie 进程。原始复验数据位于同一私有证据目录的 `recovery.` 子目录。
- 复验条件是提供适用于 Auggie 受管制品和 OpenAI 订阅的路由，并先证明流式文本、推理状态和工具 ID 能跨工具结果续轮完整回放，保留会话绑定、撤权和取消约束。路由可用后重放本项原会话，采集模型读回、订阅用量、真实工具写入、正常 SSE 终态与产物核对。当前保持已阻塞。
