# aionrs macOS 绑定连接验收记录

2026-12-07，Darwin arm64 受管 aionrs 0.2.11 通过真实 OpenAI 订阅复验。会话绑定 `session_model / openai/gpt-6.2-sol`，5 条推理记录均为 HTTP 200，工具实际写入 4 个 Rue.js 编辑器文件。双架构完整夹具仍待执行。 [订阅回执](../../ACP验收.md#aionrs-回执openai-订阅)

| 原生目标 | 制品和门控 | 后续验收 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审运行时为 0.2.11 v3，正式入口为 `aionrs-acp`，同目录须有引擎及构建回执。夹具锁定历史 Darwin arm64 v3 桥接摘要，安装发现再校验桥接和引擎。 | 原生 Chat 正向回环及 ChatGPT Responses 选模夹具待运行。历史 v3 回环走的是模型绑定及技能共存流程。 |
| `x86_64-apple-darwin` | 打包脚本未在该目标附带桥接，公开 `session_model` 能力和桥接受管沙箱启动均受架构门控。现有源码允许报告 `cli_local`，仍需外部安装及自有配置。 | 无制品网关夹具覆盖 API key Chat 和 ChatGPT Responses。两者预期在选模阶段返回 `UnsupportedCli`，上游推理计数为零。架构门控单测和网关用例均待运行。 |

[安装契约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [打包](../../../../../scripts/bundle_macos.sh) · [历史 v3 回执](../../skill-coexistence/aionrs.md) · [桥接启动门控](../../../../../crates/libs/acp-server/src/aionrs/process.rs)

共享提交 `5fe52fb082` 把准入改为受审运行时与所选连接的原生协议检查。aionrs 驱动固定 `PROVIDER=openai`、所选 `MODEL` 和私有回环 `BASE_URL`，只传会话中继令牌。中继以每个请求为单位锁定模型并拒绝路由和认证覆盖，辅助请求同样受该检查。Darwin arm64 受管运行时可通过绑定的官方 OpenAI Token Sharing 中继将 Chat 转为 Responses，其余转换仍按原有准入拒绝。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [aionrs 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs) · [请求锁定](../../../../../crates/libs/model-relay-http/src/server.rs)

Apple 芯片夹具定义两次同会话回复、越界 Read 拒绝后的同 ID 工具结果回放、取消和撤权。工具结果位置与请求次数仍需用真实桥接校准。共用验收会核对请求路径、所选模型和脱敏认证布尔值。额外辅助推理会因请求数不符被发现，尚无实际发出辅助请求的证据。`cli_local` 使用原生配置和独立凭据，需单独补验。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/aionrs.json)

## 选模门控与隔离

Intel 网关的 `PUT /v1/session/{id}/acp-model-source` 识别正式注册 key，然后校验 `session_model` 能力。仅 Apple 芯片进入受审运行时检查，Intel 在解析模型或准备启动之前返回 HTTP 400 和平台拒绝文案。无制品夹具先保存并选中连接，再检查选模拒绝与零推理请求。此处尚无实际回执。 [网关选模入口](../../../../../crates/libs/gateway-session/src/acp_options.rs) · [能力门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [回环断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

任务 136 的提交 `20f8c0ed88` 将测试工作区独立放置，并为 aionrs 使用短暂存路径。受审制品、私有启动目录和工作区的生产路径检查继续生效。 [共用验收入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

## 统一回归入口

分别在原生主机用 `rustc -vV` 核对 host。两种架构均使用下列入口，每次期望精确命中一项。Apple 芯片设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向仅含受审运行材料的目录。Intel 无制品拒绝用例无需设置该变量。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_aionrs -- --ignored --exact --nocapture
```

Intel 可另行运行生产选模能力门控单测，期望命中一项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_aionrs_intel_keeps_managed_source_gated
```
