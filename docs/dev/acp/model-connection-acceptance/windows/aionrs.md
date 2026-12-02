# aionrs Windows 绑定连接静态记录

| 原生 Rust host | 受管制品与启动 | 回环与真实账户 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 缺受审的 x64 桥接和引擎 PE 制品、摘要及 Windows 隔离传输 | 待验 |
| `aarch64-pc-windows-msvc` | 缺受审的 ARM64 桥接和引擎 PE 制品、摘要及 Windows 隔离传输 | 待验 |

前序 Windows 深度接入任务 11 的双架构合约均为 `pending`。固定引擎对照版本为 0.2.11，桥接版本由 `aionrs-acp.exe --version` 核对，引擎版本由 JSON Stream 的 `ready.version` 核对。注册表在缺受审制品时拒绝 `session_model` 和 `cli_local`。即使补齐制品，共有驱动也会在生成配置前拒绝 Windows；当前工作区新增的 Linux 候选未提供 Windows 引擎宿主协议，MCP 仍使用 Unix socket。Windows 前序需提供受审桥与引擎，以及在现有隔离边界内运行的传输。 [前序记录](../../windows/aionrs.md) · [Windows 合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/aionrs.json) · [受管驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs)

| 独立分支 | 根据当前源码预期的首个拒绝 | 统一回归断言 |
| --- | --- | --- |
| API key 原生 Chat | 保存并选中连接后，正式选模路由以 `UnsupportedCli` 拒绝 `session_model` | 选模错误匹配，回环推理请求为零 |
| ChatGPT GPT-6.1 Sol | Windows 正式网关在建立 ChatGPT 连接时拒绝 `chatgpt-token-sharing`，等任务 6 原生授权回执后再复核 | 连接错误匹配，回环推理请求为零 |

旧版聊天流统一拒绝绑定 ACP 连接。共享提交 `5fe52fb082` 改为由受审驱动和连接协议判定。本卡原生 Chat 的预期来自更早的 Windows 能力门槛，与 ChatGPT 登录独立。ChatGPT 登录门槛开放后，AionRS 仍须先满足同样的制品门槛。如果受审 Windows 驱动沿用 Chat，当前绑定连接要求原生协议匹配，Responses 组合届时预期因协议不兼容拒绝，待正式入口复核。 [选模门槛](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

当前受审实现为所选工具模型配置唯一 `PROVIDER=openai`、私有回环端点和会话中继令牌。中继在转发前校验所选模型。Windows 的实际 wire、辅助推理请求和工具历史的模型锁均待验。前序解阻后，以 [macOS 合成夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/aionrs.json) 为对照编写 Windows 正向用例，分别核对两轮回复、原工具调用 ID 和结果回放、辅助请求、取消、撤权零推理和隔离的 `cli_local`。真实账户回执单独采集。

现有 `acp_bound_windows_aionrs` 已指向 [Windows 独立夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/aionrs.json)。共享提交 `20f8c0ed88` 已接通双架构无制品场景：[共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) 在缺少 runtime 时调用 `validate_prelaunch_rejections`，只允许连接或选模阶段拒绝；正向或聊天阶段仍要求受审制品及摘要。两个原生架构各有 API key 的选模拒绝和 ChatGPT 的连接拒绝，共四个独立场景。运行器按场景启动隔离子进程，不要求 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，由真实网关路由匹配拒绝并断言零推理请求。旧的 `missing reviewed runtime metadata` 接线阻塞已消除，现有夹具及入口无需重复实现；这部分待统一回归。该拒绝入口不会启动 ACP，不能证明 Windows 引擎协议或隔离已可用。

本轮未执行 Cargo、单元测试或 Windows 实机验收。两架构均无退出码、原生协议、认证布尔值、回环回复或真实账户回执。在两种原生主机分别执行以下命令，预期各命中 1 个测试入口，每个入口含两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_aionrs -- --ignored --exact --nocapture
```

## 2026-12-03 接续核对

- API key 原生 Chat 拒绝、ChatGPT 当前生产门槛拒绝：实现和夹具已齐，待回归。任务 6 已补本机授权单元测试，但生产 `available_locally` 仍要求 Unix，故当前连接拒绝期望继续有效；未取得原生回执不改变门槛。
- API key 正向会话与 `cli_local`：仍缺 Windows 深度接入任务 11 的宿主模型/文件/MCP 协议、受审 x64/ARM64 桥与引擎 ZIP 及 SHA-256。当前工作区的 Linux 受限进程候选和现有 LPAC stdio/Job 入口不能等效替代 Windows 引擎协议，驱动仍在配置写入前拒绝 Windows，不采用非隔离回退。前序已写安装与两种来源的启动门禁、部分受管变量拒绝及版本诊断测试；本卡不修改其所有文件。
- ChatGPT 正向会话：除同样的制品与传输缺口，还依赖任务 6 的 Windows 本机授权回执及生产入口开放；开放后须重审 Chat 与 Responses 合同，不能将当前连接阶段拒绝直接改为成功。
- 本轮仅更新静态证据与任务交接，未运行 Cargo、单元测试、原生版本命令或实机验收，实际测试数仍为 0。无制品拒绝可独立按上方命令回归；正向分支待前序交付后再编写对应真实会话夹具，不能以 macOS 夹具冒充 Windows 正向能力。
