# 任务 7 Auggie CLI 订阅复验

先阅读 [公共执行规则](../plan.md)。

批次 7。任务 6 已结束并恢复环境后执行。

状态：已完成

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
- Auggie 受管桥使用 Chat Completions，选中的订阅连接使用 Responses。现有生产准入对 Auggie 要求原生协议匹配，实测符合 macOS 合同的拒绝预期。现有无状态 Chat 转换拒绝可重放的 Responses 推理项。恢复需要受审的 Auggie 订阅路由保留工具续轮所需状态，再用原会话、固定模型和原提示复验。 [macOS 准入合同](../../../docs/dev/acp/model-connection-acceptance/macos/auggie.md) · [生产协议准入](../../../crates/libs/llm-runtime/src/prompt.rs#L162) · [推理项转换](../../../crates/libs/model-protocol/src/protocol_bridge_response.rs#L95)
- 目标目录结束时仍不存在，Rue.js 普通文件摘要和目录外 Git 状态一致。未执行编辑器静态或页面行为检查，未运行 Cargo 验证。网关未重启，保留安装的受管 v2。
- 预设恢复为停用，预设列表、连接选择、安装列表和订阅模型目录读回与基线一致。删除原先隐式的内置预设覆盖被配置接口拒绝，按接口恢复为显式 `enabled=false`。本机私有证据和脱敏回执存于开发数据目录中以 `acp-auggie-subscription.` 开头的私有目录，目录权限 0700，请求头权限 0600。

## 阻塞恢复复核

- 核对共享工作区后，同一受管 v2 仍只向会话中继发出 Chat Completions。其历史转换只接收明文推理节点，遇到带加密推理状态的节点会拒绝。现有 Cursor 的 Chat 转换依赖无状态桥，无法安全重放该订阅模型的推理状态。Claude 的桥通过 Messages 的签名推理块进出，Auggie 的 Chat 协议无法直接复用这套载体。当前共享的两处相关修改分别处理 Copilot 入口和 Claude 中继观测，均未改变 Auggie 的准入。 [Auggie 模型桥](../../../patches/acp-model-source/auggie/session-model.mjs#L54) · [Claude 推理块转换](../../../crates/libs/model-protocol/src/messages_responses_result.rs#L12) · [绑定准入](../../../crates/libs/llm-runtime/src/prompt.rs#L162)
- 受管安装和模型目录均已排除为本轮断点。项目只有一个选中的可推理 OpenAI 订阅连接，模型读回启用了推理和工具。API key 可以走已有的 Chat 合同，`cli_local` 可以走原生供应商配置，两条路径都无法验证指定的 OpenAI 订阅和会话绑定。切换适配器或手工生成编辑器也无法提供 Auggie 的工具写入证据。
- 用原会话、固定模型和原提示复验，HTTP 200、curl 退出 0、0.617615 秒。SSE 仍为 1 个 `chat.error`、0 个 `chat.done` 和 0 个工具事件。会话读回 `session_model`、`selected_model=null`、`connected=false`。同会话中继请求为 0，目标目录仍不存在。编辑器静态和页面检查未运行。
- 临时启用和恢复停用均返回 HTTP 200。恢复后预设、项目连接、安装列表和模型来源均与本轮基线一致，Rue.js 文件摘要和目录外 Git 状态一致。网关仍由原进程监听，复验结束未发现 Auggie 进程。原始复验数据位于同一私有证据目录的 `recovery.` 子目录。
- 复验条件是提供适用于 Auggie 受管制品和 OpenAI 订阅的路由，并先证明流式文本、推理状态和工具 ID 能跨工具结果续轮完整回放，保留会话绑定、撤权和取消约束。路由可用后重放本项原会话，采集模型读回、订阅用量、真实工具写入、正常 SSE 终态与产物核对。本段为修复前的阻塞证据。

## 网关修复与验证计划

- 把 Chat → Responses 订阅转换限于现有受管 macOS ARM Auggie 及已绑定的 OpenAI 订阅。沿用会话权限、网关短期令牌、连接版本验证和取消机制。
- 由网关在验证上游 SSE 终态后保存推理项，按租户、项目、会话、模型、连接修订和历史摘要匹配续轮。工具结果沿用原调用 ID 和历史校验。先覆盖两轮回放、跨绑定拒绝及流截断，再构建网关并重跑原会话。

## 修复及通过证据

- macOS ARM 受管 Auggie 通过现有连接绑定进入 OpenAI 订阅 Responses 路由。网关在校验完整 SSE 和工具输出后，将加密推理状态、工具调用 ID 和参数与连接修订及规范化历史摘要关联。下一轮复用原工具 ID 及结果，回放状态仅保存在网关内存。过期连接修订和不匹配的历史无法读取原状态。
- 启动校验仅接受 Auggie 官方预设的 `AUGMENT_DISABLE_AUTO_UPDATE=1`。首个修复版用原会话选模后触发该固定环境项的拒绝，HTTP 200、curl 退出 0、2.117335 秒，SSE 有 1 个 `chat.error`、0 条订阅推理。精确匹配固定值后，按原会话、原提示和 `openai/gpt-6.2-sol` 复跑成功。
- 成功轮 HTTP 200、curl 退出 0、231.087979 秒，SSE 有 1 个 `chat.done`、0 个 `chat.error`、2 个成功编辑事件。同会话 15 条 OpenAI 中继请求全部 HTTP 200，请求与响应模型均为 `gpt-6.2-sol`。执行期间 `connected=true`，结束后 `connected=false`。会话读回确认 `acp-auggie / auggie`、`full_access=true` 和 `session_model / openai/gpt-6.2-sol`。
- 原 Rue.js 工作区的 `acpdemo/auggie/` 新增 6 个源文件和 3 个构建文件。源码静态核对与 Vite 配置语法检查通过。Auggie 在同一会话内执行的 Vite 生产构建及 Playwright 实测通过，覆盖 Unicode 实时计数、刷新恢复、清空后刷新和禁用存储提示。目标外 Git 状态一致。普通文件摘要另有 3 个 RustCodeGraph 运行文件及 2 个并行 Cursor 文件变化。Auggie 的两次成功编辑事件均只指向 Auggie 目录。
- 临时启用和恢复停用均 HTTP 200。预设、安装、连接及默认模型来源读回与成功轮基线一致。成功轮复用共享槽位 1 的构建，二进制 SHA-256 为 `2ac2d9973efb93ef116888f349752c63d4db6a8d1ff195a13b1d2f0dd8c59fd8`。临时网关退出 0，监听释放。主开发网关继续监听。原始证据保存在开发数据目录中以 `acp-auggie-subscription.` 开头的私有目录，权限 0700，请求头权限 0600。
- 传输定向验证 `cargo test -p model-transport --lib --features test-support,tokio-util/rt auggie_subscription` 在槽位 1 实际执行 2 个，全部通过。仅启用 `test-support` 会因已有测试引用 `tokio_util::task` 缺少 `rt` 特性而编译失败，补充现有依赖特性后通过。网关构建使用槽位 1。共用传输模块的 OpenClaw 判定位置已在 `3d6a1cc361` 单独修正。macOS 矩阵中的合成订阅用例已更新，留待公共回归。
- 启动环境定向验证 `cargo test -j 4 -p llm-runtime --lib auggie_bound_environment_allows_only_the_pinned_update_guard` 在槽位 1 实际执行 1 个，通过。首次编译遇到共享工作区的中继历史类型正在更名，接口同步后复跑通过。校验覆盖固定开关值、认证注入和尝试启用自动更新。

## 共享工作区补充回归

- 纳入 Cursor、Gemini 和 OpenClaw 的共享变更后，在 `be5e6eb15b` 基线上对 Auggie 传输重跑定向测试，实际执行 2 个，全部通过。原会话仍以首次真实通过的记录为准。现有 9 个目标文件的 SHA-256 均与成功轮一致，开发网关上的 Auggie 预设仍为停用。
- macOS ARM 受管回归首次编译被会话宿主测试夹具缺少 `cursor` 字段阻塞。补为 `None`，保持原来的无游标查询，再用相同过滤条件重跑。
- 原生回归 `cargo test -j 4 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_auggie -- --ignored --exact --nocapture` 在共享槽位 1 实际执行 1 个测试，覆盖 2 个隔离场景。受管 Auggie 0.37.1 v2 的 API key 和订阅场景各执行 3 轮、4 条推理，均通过工具结果续接、取消后上游断流和撤权后零新增推理。订阅夹具确认加密推理状态随工具结果回放。首个受管回归已到达撤权，零新增推理断言通过，拒绝文案仍沿用其他适配器的提示。夹具改为精确核对当前目录查不到已撤权模型的错误后，全项通过。
- 原生回归使用私有受管安装副本、合成凭据与回环上游，未修改开发网关的连接或预设。原始回归证据保存在此前私有证据目录的 `shared-head.` 子目录。
