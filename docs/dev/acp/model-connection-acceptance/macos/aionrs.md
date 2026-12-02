# aionrs macOS 绑定连接验收记录

本次完成静态核对和用例编写。双架构原生执行、Cargo 编译、单元测试、红灯和绿灯均未运行。尚无本次退出码、实际推理计数、认证回执或真实账户回执。

| 原生目标 | 制品和门控 | 后续验收 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审运行时为 0.2.11 v3，正式入口为 `aionrs-acp`，同目录须有引擎及构建回执。夹具锁定历史 Darwin arm64 v3 桥接摘要，安装发现再校验桥接和引擎。 | 原生 Chat 正向与 ChatGPT Responses 拒绝对照，均待运行。历史 v3 回环走的是模型绑定及技能共存流程。 |
| `x86_64-apple-darwin` | 打包脚本未在该目标附带桥接，公开 `session_model` 能力和桥接受管沙箱启动均受架构门控。现有源码允许报告 `cli_local`，仍需外部安装及自有配置。 | 已编写架构门控用例。共用网关用例要求受审制品，目前无 Intel 桥接与引擎配对回执，夹具只登记 Apple 芯片。 |

[安装契约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [打包](../../../../../scripts/bundle_macos.sh) · [历史 v3 回执](../../skill-coexistence/aionrs.md) · [桥接启动门控](../../../../../crates/libs/acp-server/src/aionrs/process.rs)

旧入口对绑定连接返回 `Use the official client's local model source for this connection`。共享提交 `5fe52fb082` 把准入改为受审运行时与所选连接的原生协议检查。现有 aionrs 驱动固定 `PROVIDER=openai`、所选 `MODEL` 和私有回环 `BASE_URL`，只传会话中继令牌。中继以每个请求为单位锁定模型并拒绝路由和认证覆盖，辅助请求同样受该检查。当前绑定连接准入要求带认证的同协议路由。ChatGPT 的 Responses 因此预期在选模阶段拒绝，上游推理计数为零。通用协议转换器的存在未改变当前准入。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [aionrs 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs) · [请求锁定](../../../../../crates/libs/model-relay-http/src/server.rs)

[Apple 芯片夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/aionrs.json) 定义两次同会话回复、越界 Read 拒绝后的同 ID 工具结果回放、取消和撤权。工具结果位置与请求次数仍需用真实桥接校准。共用验收会核对请求路径、所选模型和脱敏认证布尔值。额外辅助推理会因请求数不符被发现，尚无实际发出辅助请求的证据。`cli_local` 使用原生配置和独立凭据，需单独补验。

## 当前阻塞

共用验收将子进程的工作目录、网关工作区及 `TMPDIR` 设为同一目录，且把受审引擎复制到该目录下。macOS driver 明确禁止引擎及私有启动目录位于工作区内。这一确定的目录冲突由任务 8 的共用入口或任务 136 接线收口解决。应把测试工作区、受审制品和私有临时路径隔离，并为 aionrs 的 Unix socket 留足路径长度。生产驱动继续保留路径检查。 [共用验收入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [网关夹具](../../../../../crates/vw-agent/src/provider/connections/end_to_end_tests.rs) · [私有启动目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

## 统一回归入口

分别在原生主机用 `rustc -vV` 核对 host。Apple 芯片在共用入口接线完成后，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含受审运行材料的目录。以红灯或绿灯对应源码执行同一命令，期望精确命中一项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_aionrs -- --ignored --exact --nocapture
```

Intel 在当前制品门控下执行专用拒绝回归，期望精确命中一项。取得受审成对制品前，本记录只追踪门控与零放行预期。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_aionrs_intel_keeps_managed_source_gated
```
