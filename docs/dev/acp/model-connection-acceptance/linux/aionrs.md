# aionrs Linux 绑定连接静态记录

| 原生 Rust host | 受管制品与启动 | 回环与真实账户 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 缺受审的 GNU x64 桥接和引擎双制品、摘要及隔离启动 | 待验 |
| `aarch64-unknown-linux-gnu` | 缺受审的 GNU ARM64 桥接和引擎双制品、摘要及隔离启动 | 待验 |

固定引擎预期为 aionrs 0.2.11，源码提交为 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`。`aionrs-acp` 是 ACP 桥，桥接版本由 `--version` 提供，引擎版本由 JSON Stream 的 `ready.version` 确认。生产安装的 Linux profile 为 `Unavailable`，模型驱动槽返回 `None`。受管引擎启动限制为 Apple 芯片 macOS，受管引擎和 MCP 子进程的启动均依赖 `sandbox-exec`。Linux 深度接入任务 6 负责双制品及隔离前序。 [安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/aionrs.rs) · [Linux 模型驱动槽](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/linux/aionrs.rs) · [引擎启动](../../../../../crates/libs/acp-server/src/aionrs/process.rs) · [MCP 启动](../../../../../crates/libs/acp-server/src/aionrs/mcp.rs) · [前序静态记录](../../mcp-acceptance/linux/aionrs.md)

旧版在聊天流入口统一拦截绑定连接。共享提交 `5fe52fb082` 将其改为按已审驱动与连接协议准入。当前 Linux 分支的首个生产拒绝出现在模型来源选择阶段，原因是 `UnsupportedCli`。两种架构的夹具分别定义 API key 原生 Chat 及 ChatGPT Responses 的拒绝预期。共有测试先建立并选择回环连接，再走正式选模路由，断言错误和零推理请求。任务 8 或 136 须在共有夹具解析中为 Linux aionrs 接入无制品分支，并限定为选模拒绝。当前解析器会先报 `missing reviewed runtime metadata`。 [Linux 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/aionrs.json) · [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [共有夹具入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

现有受审驱动静态表明客户端协议基线为 Chat。它为桥接配置唯一 `PROVIDER=openai`、所选 `MODEL`、私有回环 `BASE_URL` 和会话中继令牌。中继校验每个获转发请求的模型，辅助推理和含历史工具结果的推理同样经过此检查。Linux 还无正式驱动可取证实际 wire。按当前绑定连接的同协议准入合同，若 Linux 驱动沿用 Chat，ChatGPT Responses 组合预期因协议不匹配拒绝，推理请求应为零。当前夹具断言更早触发的 Linux 平台门控。 [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [受审驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [中继请求校验](../../../../../crates/libs/model-relay-http/src/server.rs)

前序解阻后，在各 GNU host 上用 `rustc -vV` 核对架构并记录桥接及引擎版本、摘要和源码。补正式安装发现及原生 Chat 正向用例，分别记录两轮回复、原工具调用 ID 及结果回放、辅助请求所选模型锁、取消和撤权。另用隔离原生配置验收 `cli_local`，并留存获授权的真实账户回执。可参照 [macOS Chat 正向夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/aionrs.json) 的两轮、工具和撤权预期，Linux 请求次序以原生受管运行结果为准。

本轮未执行 Cargo、测试或实机验收。双架构均无执行记录、退出码、原生请求协议或认证布尔值。统一回归时每架构预期命中 1 项测试。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_aionrs -- --ignored --exact --nocapture
```
