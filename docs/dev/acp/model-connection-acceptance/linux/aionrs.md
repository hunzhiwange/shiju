# aionrs Linux 绑定连接静态记录

| 原生 Rust host | 受管制品与启动 | 回环与真实账户 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 缺受审的 GNU x64 桥接和引擎双制品、摘要及隔离启动 | 待验 |
| `aarch64-unknown-linux-gnu` | 缺受审的 GNU ARM64 桥接和引擎双制品、摘要及隔离启动 | 待验 |

固定引擎预期为 aionrs 0.2.11，源码提交为 `8e61a90329fa9f67c4fdf7e97fe02c24dba33f75`。`aionrs-acp` 是 ACP 桥，桥接版本由 `--version` 提供，引擎版本由 JSON Stream 的 `ready.version` 确认。生产安装的 Linux profile 为 `Unavailable`，模型驱动槽返回 `None`。受管引擎启动限制为 Apple 芯片 macOS，受管引擎和 MCP 子进程的启动均依赖 `sandbox-exec`。Linux 深度接入任务 6 负责双制品及隔离前序。 [安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/aionrs.rs) · [Linux 模型驱动槽](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/linux/aionrs.rs) · [引擎启动](../../../../../crates/libs/acp-server/src/aionrs/process.rs) · [MCP 启动](../../../../../crates/libs/acp-server/src/aionrs/mcp.rs) · [前序静态记录](../../mcp-acceptance/linux/aionrs.md)

旧版在聊天流入口统一拦截绑定连接。共享提交 `5fe52fb082` 将其改为按已审驱动与连接协议准入。当前 Linux 分支的首个生产拒绝出现在模型来源选择阶段，原因是 `UnsupportedCli`。两种架构的夹具分别定义 API key 原生 Chat 及 ChatGPT Responses 的拒绝预期。共有测试先建立并选择回环连接，再走正式选模路由，断言错误和零推理请求。2026-12-03 重查后，原有共有解析阻塞已消除：`parse_card` 在缺少 runtime 时调用 `validate_prelaunch_rejections`，仅允许连接或选模阶段拒绝，禁止无制品声明 Chat 阶段或成功回复。本卡四个用例均为选模拒绝，现有 `acp_bound_linux_aionrs` 正式注册可直接消费，不需 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。共有执行器为每个用例创建独立目录与子进程，在选择回环连接后请求 `PUT /session/{id}/acp-model-source`，核对预期错误和零推理请求，并输出 `artifact=unavailable`。此独立分支实施完整，待双架构统一回归；这不是 ACP 启动或实际协议成功的证据。 [Linux 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/aionrs.json) · [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [共有夹具入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

现有受审驱动静态表明客户端协议基线为 Chat。它为桥接配置唯一 `PROVIDER=openai`、所选 `MODEL`、私有回环 `BASE_URL` 和会话中继令牌。中继校验每个获转发请求的模型，辅助推理和含历史工具结果的推理同样经过此检查。Linux 还无正式驱动可取证实际 wire。按当前绑定连接的同协议准入合同，若 Linux 驱动沿用 Chat，ChatGPT Responses 组合预期因协议不匹配拒绝，推理请求应为零。当前夹具断言更早触发的 Linux 平台门控。 [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [受审驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [中继请求校验](../../../../../crates/libs/model-relay-http/src/server.rs)

前序任务 6 的最新交付已包含桥接版本与发现探针、MCP 调用 ID 绑定和候选制品摘要核验，但安装 profile 与模型驱动仍拒绝 Linux。正向链路仍缺实现所需的隔离启动及正式受审双制品，不能仅以延后实机验证处理。现有 Bubblewrap 的 Unix 套接字和空只读工作区无法等价满足引擎回环 HTTP、工作区、私有可写状态、只读技能视图及 MCP 独立只读无网络进程的合同；保留任务卡的已阻塞状态，只将现有拒绝分支列为待回归。

前序解阻后，在各 GNU host 上用 `rustc -vV` 核对架构并记录桥接及引擎版本、摘要和源码。补正式安装发现及原生 Chat 正向用例，分别记录两轮回复、原工具调用 ID 及结果回放、辅助请求所选模型锁、取消和撤权。另用隔离原生配置验收 `cli_local`，并留存获授权的真实账户回执。可参照 [macOS Chat 正向夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/aionrs.json) 的两轮、工具和撤权预期，Linux 请求次序以原生受管运行结果为准。

本轮只更新本卡与证据记录，现有夹具和共有接线无需重复实现。未执行 Cargo、测试或实机验收。双架构均无执行记录、退出码、原生请求协议或认证布尔值。统一回归时每架构预期命中 1 项测试，内部覆盖 API key Chat 与 ChatGPT Responses 两个独立选模拒绝分支；预期输出两条 `phase=selection rejected=true inference_requests=0` 及对应的 `artifact=unavailable`，不能记录为实际 Chat/Responses wire 或真实账户认证成功。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_aionrs -- --ignored --exact --nocapture
```
