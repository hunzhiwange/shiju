# Amp ACP macOS 模型连接静态记录

2026-12-07 在 macOS ARM 开发网关完成真实 OpenAI Token Sharing 订阅回合。Intel 的无制品门控沿用 `20f8c0ed88`，原生结果待采集。 [订阅验收回执](../../ACP验收.md#amp-回执openai-订阅)

| 原生目标 | 当前制品和门控 | 待验项目 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `amp-acp@0.12.0` 与 `@sourcegraph/amp@0.0.1778732631-gc5875c`，受管修订 `amp-acp-0.12.0-model-source-v6`。ACP stdio 入口为 `node_modules/.bin/amp-acp`，空参数，解析到 `amp-acp/dist/index.js`，SHA-256 为 `d56eae64eb5cf820fd6ea982e8298cedca182a1b52fe104965ee89fa19ed40c9`。注册表继续核验控制桥、Worker 启动器及 Worker 本体。 | Messages API key 两轮回环、订阅选模夹具、取消与撤权。 |
| `x86_64-apple-darwin` | 受管安装和 `session_model` 受架构门控。无制品夹具覆盖 Messages API key 和 ChatGPT 两种模拟连接，预期在选模时以 `UnsupportedCli` 拒绝且推理上游零请求。 | 执行来源门控单测和网关负向用例。正向启动仍受平台门控，缺 Intel 受审运行时、Node 及本地 Worker 隔离回执。 |

[安装入口与平台门控](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [既有 arm64 技能验收](../../skill-coexistence/amp-acp.md#受管-v5-复验)

Amp 驱动固定使用 Anthropic Messages，要求工具能力、空参数和私有回环端点。控制桥在 `/v1/messages` 只发送会话 Bearer 令牌。网关对 Messages API key 连接使用上游 `x-api-key`。Apple 芯片的官方 OpenAI Token Sharing 连接使用 Messages 到 Responses 的转换，保留工具结果和加密推理回放，采用所选模型的默认推理设置。订阅夹具核对会话选模和零推理请求。真实订阅工具回合见上方回执。两种架构均关闭 `cli_local`。

[Amp 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs) · [协议与来源门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Worker 控制桥](../../../../../patches/acp-model-source/amp-acp/local.mjs)

Intel 夹具选中模拟连接后调用 `PUT /session/{session_id}/acp-model-source`。生产入口先检查 `session_model` 能力，在解析模型、匹配协议及准备启动前返回「当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体」。两个用例均断言拒绝响应及零推理请求，流程在选模阶段结束。Intel 单测通过同一个能力校验器检查 `session_model` 和 `cli_local`。 [生产选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [网关断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

Apple 芯片正向夹具使用生产网关选模与 `/chat/stream`，预期完成两轮回复，首轮经宿主 `Read` 读取工作区中的合成 `models.json`，校验同一 `tool_use.id`、`tool_result.tool_use_id` 和读取内容进入续轮，之后取消流式第三轮并验证撤权后零新增推理。共享回归入口仍需为 Amp 的只读探针接上单次审批，限定当前会话、`Read` 和夹具路径。若固定 Worker 发出非流式 `set_title` 请求，共用回归入口需同样核对所选模型和鉴权，再返回独立的 Messages JSON 响应。消息位置、读取结果的内容形态与辅助请求顺序待原生首跑确认。

[Amp 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/amp-acp.json) · [共享验收入口](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [既有只读审批探针](../../../../../scripts/verify_acp_skill_coexistence.py)

两种架构各先用 `rustc -vV` 核对 Rust host，定向单测预期各命中 3 项，网关入口预期各命中 1 项。Intel 无需 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，记录两种连接的选模拒绝与零推理请求。Apple 芯片待补齐 Amp 只读审批接线后，以 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的 v6 安装树及本架构 Node，记录版本、摘要、协议、认证布尔值及执行分支。两种架构均记录 OS、源码版本、退出码和有效断言数。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_amp_acp_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_amp_acp -- --ignored --exact --nocapture
```
