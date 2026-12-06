# 任务 5 Gemini CLI 订阅复验

先阅读 [公共执行规则](plan.md)。

批次 5。任务 4 已结束并恢复环境后执行。

状态：已阻塞

历史原请求来自 `d48b4f1850` 的 `.plans/2026-11-10-ACP安装与编辑器验收/5-gemini.md`。本项使用 `ACP_AGENT=acp-gemini`、后端 `gemini` 和目标 `acpdemo/gemini/`。选用 OpenAI 订阅 `openai/gpt-6.2-sol`。

## 原用户提示

```text
帮我用 Rue.js 实现一个纯文本编辑器，支持输入、实时显示字数、刷新后恢复内容。只写到 acpdemo/gemini/，不修改目录外文件。使用本仓库的 @rue-js/rue；在目标目录内提供可运行页面与运行说明。
```

## 验收

1. 在开发网关核实 `gemini` 受管安装、`acp-gemini` 预设和实际订阅选模，按公共规则在独立会话运行原提示。
2. 记录 HTTP、退出码、SSE 终态、实际工具写入、会话绑定与订阅模型读回。发生失败时记录本项首个断点、修复和复验结果。
3. 核对 `acpdemo/gemini/` 以及目录外差异。静态检查编辑器文件与运行说明。只记录本项实际运行的页面检查。 保存脱敏回执并恢复临时配置。

## 执行记录

- 2026-12-06 复用 macOS ARM 开发网关 `127.0.0.1:42617`，PID 51321，二进制 SHA-256 为 `feb85a483d55d2220819e64851ada1a6587fdcae237d04bc851ce4882db1650b`。使用原 Rue.js 工作区，`acpdemo/gemini/` 起始不存在。`acp-gemini` 已启用，安装列表报告 Gemini 已安装。项目已选中可推理的 `openai / chatgpt-token-sharing`，`/v1/provider` 列出 `gpt-6.2-sol`，`/v1/models` 返回网关默认模型。
- 首轮 HTTP 200、curl 退出 0、0.697374 秒，SSE 有 1 个 `chat.error`、0 个 `chat.done`。首个断点为 `session_model` 的受管运行时准入，能力读回原因是 `unsupported_cli`。受管安装接口 HTTP 200、curl 退出 0、2.509628 秒，补齐 `gemini-0.66.0-model-source-v3`。入口解析到 `bundle/gemini.js`，版本 0.66.0、版本命令退出 0。7 个文件的 SHA-256 均匹配合同，入口摘要为 `f48ad00f929e699361d442440e89a70ab08342f9042ea22f99f0e9ff4bf60ba6`。
- 沿用原会话重发原提示，HTTP 200、curl 退出 0、0.620405 秒。SSE 有 1 个 `chat.error`、0 个 `chat.done`，网关返回「此 ACP 不支持所选连接的模型协议，请更换模型或连接」。受审 Gemini 绑定协议要求原生 Gemini，OpenAI 订阅走 Responses，与 [macOS 准入记录](../../docs/dev/acp/model-connection-acceptance/macos/gemini.md) 的预期一致。会话摘要和 ACP 选项均为 HTTP 200，确认 `acp-gemini / gemini`、`full_access=true` 和 `session_model`，`selected_model=null`、`connected=false`。同会话中继账本 0 条，成功工具写入 0 次。
- 目标目录结束时仍不存在，静态产物和页面行为检查均未执行。目录外 Git 状态一致，普通文件摘要仅发现 3 个被 Git 忽略的 RustCodeGraph 数据库运行文件变更。预设、项目连接和安装列表读回与基线一致，未设置临时配置。能力接口在受管补装后报告支持 `session_model`，保留 v3，网关未重启。
- 原始证据与脱敏回执保存在本机开发数据目录下以 `acp-gemini-subscription.` 开头的私有目录，目录权限为 `0700`，请求头权限为 `0600`。

## 阻塞恢复复核

- 网关源码已有可复用的 Gemini → Chat → Responses 请求转换及 Responses → Chat → Gemini 流转换。受绑定的 `chatgpt-token-sharing` 流式中继已有回环用例，覆盖文本、函数调用及结果 ID 的续接。现有用例直接调用中继层，正向回环使用合成凭据和模型。真实 Gemini ACP 走固定订阅模型的选模、启动和工具续接仍待验。 [中继实现](../../crates/libs/model-transport/src/provider_transport.rs) · [回环用例](../../crates/libs/model-transport/src/model_connections_relay_tests.rs)
- 生产 ACP 在选模时先经 `acp_connection_protocol` 校验。Gemini 驱动报告原生 Gemini，准入仅对 Claude Messages 和 Cursor Chat 启用到 OpenAI Responses 的专项转换；通用中继的转换表在该检查之后才有机会生效。在既有准入下没有可用的局部修复。缺项是 Gemini 专项跨协议准入，以及受管运行时与固定订阅的端到端验证。新增路径时需沿用选中连接、模型与连接修订绑定，校验 Responses 端点、订阅认证及转换能力，并明确 Gemini 无法无损映射的推理历史和控制字段的处理。 [选模准入](../../crates/libs/llm-runtime/src/prompt.rs#L162) · [订阅能力校验](../../crates/libs/model-transport/src/routing_selection.rs#L218)
- 在同一网关、同一会话中重放原提示，HTTP 200、curl 退出 0、1.014281 秒，仍在协议准入收到 1 个 `chat.error`、0 个 `chat.done`。`selected_model=null`、`connected=false`，同会话中继请求及成功工具写入均为 0。连接、预设、安装列表和模型来源读回均与恢复复核前一致，保留受管 v3。工作区文件摘要及目录外 Git 状态一致，目标目录仍不存在。此次未改配置或重启网关，未运行页面检查或 Cargo 验证。追加证据位于同一私有目录的 `recovery.` 子目录。
- 等受审 Gemini → OpenAI Responses 绑定路径可用后，保持 `session_model / openai/gpt-6.2-sol`，沿用原会话重跑。复验需读回绑定模型，核对实际订阅中继、至少一次工具调用及结果续接、1 个 `chat.done` 与 0 个 `chat.error`，再检查目标文件、运行说明和目录外差异。
