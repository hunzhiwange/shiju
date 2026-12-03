# Corust Agent Linux 模型连接静态记录

| 原生 Rust host | 安装合同 | 待验范围 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | v0.6.0 固定资产 `419147802`，glibc 最低 2.39。入口为 `config/acp-runtime/corust-agent-0.6.0-linux-x64-native/corust-agent-acp`，ACP 参数为空。 | 已编写 API key 与 ChatGPT 两个选模拒绝场景。`cli_local` 使用任务 15 的真实 ACP 探针，原生回执待补。 |
| `aarch64-unknown-linux-gnu` | v0.6.0 安装清单仅收录 x86_64 原版。 | 已编写无制品的 API key 与 ChatGPT 选模拒绝场景。任务 15 的原生安装拒绝待验。 |

x86_64 原版入口的清单 SHA-256 为 `3392fe6c6609a84824323f755b720f31f2d158ab6c74dbe360843334e02f1547`。夹具核对摘要和正式安装发现路径。实际宿主、版本、摘要及制品启动留待原生回归记录。 [制品清单](../../../../../patches/acp-model-source/corust-agent/linux-x64.json) · [Linux 深度验收记录](../../mcp-acceptance/linux/corust-agent.md)

旧聊天流入口曾统一拒绝绑定连接。共享提交 `5fe52fb082` 改为按适配器和连接协议准入。当前正式 Linux 分派未注册 Corust 的受审驱动，选模在解析模型和配置启动前返回 `UnsupportedCli`。双架构夹具复用 `acp_bound_linux_corust_agent`，从网关选择各自的回环连接，再调用正式选模路由。每种架构的两个场景均断言平台错误和上游零推理请求。新增 Linux 单测直接调用驱动配置，检查隔离门槛及拒绝后无 Corust 配置、启动引用或会话模型。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/corust-agent.json) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)

任务 15 的探针已同步正式选模路由的拒绝文案。其原版 `cli_local` 场景通过原生配置访问 `/v1/onerouter/models` 和 `/v1/onerouter/chat/completions`，预期使用流式 Chat。探针核对同会话历史、取消后续轮、恢复以及原生读取审批，并用原始 `tool_call_id` 核对工具结果。当前 Linux 拒绝显式会话 MCP 挂载。只读图谱工具的审批、执行及同一调用 ID 的回放依赖受审的 Linux MCP 隔离。 [原生探针](../../../../../scripts/acp_skill_coexistence/corust_agent_linux_acceptance.py) · [Linux 门控用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust_linux_tests.rs)

Corust 的 Chat 与 ChatGPT 连接的原生 Responses 合同不匹配。当前夹具预期先命中平台门控。受审 Linux 中继入口和隔离齐备后，再验原生 Chat 绑定的正向会话及撤权后零新增请求，以及 ChatGPT 的协议拒绝。授权真实账户另行取证。 [Corust 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs) · [协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

## 统一回归

2026-12-03 接续核对：前序提交 `6c23cfcac3`、`0e2e59160c` 已提供 x86_64 固定原版安装及 `cli_local` 探针；提交 `7105c21b97` 已补 ARM64 无制品选模分支。上述安装、原生配置会话与双架构选模拒绝分别待回归，不再以缺 ARM64 制品阻断 x86_64 `cli_local` 或任一架构的选模拒绝验证。

仍缺实施输入的分支是两种架构的正向 `session_model` 及会话 MCP：正式 Linux 驱动表未登记 Corust，`corust::configure` 仍在写配置前拒绝 Linux；现有 `launcher.py` 的原生启动命令固定使用 `/usr/bin/sandbox-exec`，不能复用为 Linux 启动边界。需前序任务 15 交付按制品摘要核验的 Linux 中继入口、原生子进程与 MCP 隔离接线，再由共享驱动所有者接入；ARM64 原生会话另缺固定 GNU ARM64 制品及摘要（当前清单只含 x86_64）。通用隔离基础设施的改动本身不能替代此适配器接线与受审产物。授权真实账户仅影响真实账户取证，不阻断回环与负向用例。

本次补写独立单测，确认 API key Chat 和 Responses 上游均不会改变 Corust 的原生 Chat wire；加强直接驱动拒绝断言，确认命令、参数、环境保持原值，私有目录无配置文件，释放 profile 后目录删除。没有放行新的模型来源能力。

两种原生 GNU 主机分别执行 `rustc -vV` 核对宿主。x86_64 设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含固定原版制品的无凭据目录，按夹具路径摆放。ARM64 选模拒绝场景无需运行时制品。每种架构的绑定入口预期命中 1 项，包含两个选模拒绝场景。两种架构都可另跑 Linux 门控单测及任务 15 的原生探针。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_corust_agent -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_corust_agent_
```

本轮仅静态核对，实际测试数为 0。红灯、绿灯、回环、真实账户与两种架构的原生验收均待回归。回归记录源码版本、宿主、制品摘要、退出码、有效断言数、请求协议和脱敏认证布尔值。
