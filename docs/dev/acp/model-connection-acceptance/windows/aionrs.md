# aionrs Windows 绑定连接静态记录

| 原生 Rust host | 受管制品与启动 | 回环与真实账户 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 缺受审的 x64 桥接和引擎 PE 制品、摘要及 Windows 隔离传输 | 待验 |
| `aarch64-pc-windows-msvc` | 缺受审的 ARM64 桥接和引擎 PE 制品、摘要及 Windows 隔离传输 | 待验 |

前序 Windows 深度接入任务 11 的双架构合约均为 `pending`。固定引擎对照版本为 0.2.11，桥接版本由 `aionrs-acp.exe --version` 核对，引擎版本由 JSON Stream 的 `ready.version` 核对。注册表在缺受审制品时拒绝 `session_model` 和 `cli_local`。即使补齐制品，共有驱动也会在生成配置前拒绝 Windows，现有受管引擎依赖 Darwin 沙箱，MCP 使用 Unix socket。Windows 前序需提供受审桥与引擎，以及在现有隔离边界内运行的传输。 [前序记录](../../windows/aionrs.md) · [Windows 合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/aionrs.json) · [受管驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs)

| 独立分支 | 根据当前源码预期的首个拒绝 | 统一回归断言 |
| --- | --- | --- |
| API key 原生 Chat | 保存并选中连接后，正式选模路由以 `UnsupportedCli` 拒绝 `session_model` | 选模错误匹配，回环推理请求为零 |
| ChatGPT GPT-6.1 Sol | Windows 正式网关在建立 ChatGPT 连接时拒绝 `chatgpt-token-sharing`，等任务 6 原生授权回执后再复核 | 连接错误匹配，回环推理请求为零 |

旧版聊天流统一拒绝绑定 ACP 连接。共享提交 `5fe52fb082` 改为由受审驱动和连接协议判定。本卡原生 Chat 的预期来自更早的 Windows 能力门槛，与 ChatGPT 登录独立。ChatGPT 登录门槛开放后，AionRS 仍须先满足同样的制品门槛。如果受审 Windows 驱动沿用 Chat，当前绑定连接要求原生协议匹配，Responses 组合届时预期因协议不兼容拒绝，待正式入口复核。 [选模门槛](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

当前受审实现为所选工具模型配置唯一 `PROVIDER=openai`、私有回环端点和会话中继令牌。中继在转发前校验所选模型。Windows 的实际 wire、辅助推理请求和工具历史的模型锁均待验。前序解阻后，以 [macOS 合成夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/aionrs.json) 为对照编写 Windows 正向用例，分别核对两轮回复、原工具调用 ID 和结果回放、辅助请求、取消、撤权零推理和隔离的 `cli_local`。真实账户回执单独采集。

现有 `acp_bound_windows_aionrs` 已指向 [Windows 独立夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/aionrs.json)。任务 8 或 136 需接入双架构无制品场景。当前 [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) 会先报 `missing reviewed runtime metadata`。接线应限定为 API key 的选模拒绝和 ChatGPT 的连接拒绝，要求推理请求为零，并继续要求正向或聊天阶段分支提供受审制品及摘要。

本轮未执行 Cargo、单元测试或 Windows 实机验收。两架构均无退出码、原生协议、认证布尔值、回环回复或真实账户回执。接线后在两种原生主机分别执行以下命令，预期各命中 1 个测试入口，每个入口含两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_aionrs -- --ignored --exact --nocapture
```
