# Nova Windows 模型连接静态记录

本轮在源码基线 `260c813564` 上核对生产入口并编写用例。红灯、绿灯、Cargo 检查、编译、单元测试和原生验收均未执行，实际测试命中 0 项。两架构的运行版本、退出码、推理协议、认证布尔值、回环结果及真实账户结果均待采集。

| 原生 Rust host | Nova 1.1.65 候选 | 生产制品状态 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 通用 npm 包。包装器映射的 `@compass-ai/nova-win32-x64` 固定版本在前序查询中返回 404。 | `pending`，待核对原生 Node、固定依赖及实际启动身份。 |
| `aarch64-pc-windows-msvc` | 同一 npm 包。包装器走 JS 回退路径，前序查询的 ARM64 专用包返回 404。 | `pending`，待独立核对 ARM64 原生 Node、固定依赖及实际启动身份。 |

候选归档的合同 SHA-256 为 `c6ee0d8206e169a2fc563c6a50a2e1a01f1604e02015b1d671722a41909930b4`，包装器为 `82f4ea07714bc0227d9c7206420acc1fdb41cd2f4a2886d1146db47af456119b`。Windows 生产安装暂无 Nova 受审 Node 入口。受管会话还缺供应商许可的会话扩展、与同一私有中继绑定的子代理及 MCP 执行，以及对应的 DACL、重解析点与进程隔离回执。当前生产合约关闭 `session_model` 和 `cli_local`。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/nova.json) · [前序安装与隔离记录](../../windows/nova.md)

## 连接对照

旧版 `stream_inner` 统一拒绝带绑定连接的 ACP。共享提交 `5fe52fb082` 改为按受审来源和原生协议准入。Nova 固定使用 Messages。Windows 正式选模先查来源能力，Nova 驱动也在注入中继环境或写入模型配置前拒绝启动。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Nova 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/nova.rs)

| 分支 | 静态预期 |
| --- | --- |
| 供应商 API key，Messages → Messages | 网关建立并选中回环供应商连接后，选模在来源能力门槛返回 `UnsupportedCli`，预期上游推理请求为零。此分支独立于 ChatGPT 登录。 |
| ChatGPT GPT-6.1 Sol，Messages → Responses | 当前 Windows 生产网关在建立连接时返回 `unsupported model connection method`，预期上游推理请求为零。本机登录获验后仍须核对 Nova 来源门槛。即使来源通过，当前绑定准入要求匹配的原生协议，Responses 专用端点在此组合下不适用。实际拒绝及阶段待原生验证。 |
| `cli_local` | 当前生产合约关闭。前序交付并发布此来源后，用 Nova 自有授权及独立配置目录验收。 |

受审运行时交付后，从正式聊天入口优先验证供应商连接的流式 `POST /v1/messages`，核对两轮续接、工具调用与结果 ID 回放、取消及撤权后零新增请求。普通子代理须复核同一会话的私有 Messages 中继和撤权边界，沿用现有签名与思考约束。分别保存回环及获授权真实账户的脱敏回执。 [受管模型描述](../../../../../patches/acp-model-source/nova/session-model.mjs) · [ChatGPT 本机授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

任务 8 已登记入口。双架构夹具只声明连接或选模阶段的拒绝，省略受审制品。共用解析器目前会先报 `missing reviewed runtime metadata`，任务 136 负责接通此类 Windows 拒绝用例，并保持正向及聊天阶段仍要求受审入口。夹具使用正式 Nova key，两个分支各在隔离网关执行。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/nova.json) · [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共用解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两台原生 Windows 主机分别确认 Rust host。共享接线就绪后，集成入口每架构预期命中 1 项并覆盖两个拒绝分支，驱动单测预期命中 3 项。记录源码版本、宿主、制品或候选的实际版本和摘要、命令、退出码、实际测试数及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。如果实测推理请求为零，实际协议与认证结果记为不适用。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_nova_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_nova -- --ignored --exact --nocapture
```
