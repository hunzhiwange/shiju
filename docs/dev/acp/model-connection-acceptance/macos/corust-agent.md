# Corust Agent macOS 绑定模型连接

2026-12-02 完成静态核对和夹具编写。红灯、绿灯、Cargo、单元测试和两种架构的原生验收均留待统一回归。本轮命中 0 项，回环与真实账户均无退出码、模型回复或认证布尔值回执。

| 原生 Rust host | 固定制品与来源门控 | 待验项 |
| --- | --- | --- |
| `aarch64-apple-darwin` | v0.6.0 Darwin ARM64 归档，资产 `419147804`。受审入口为 `config/acp-runtime/corust-agent-0.6.0-model-source-v4/corust-agent-acp`，ACP 参数为空。只有发现受审安装才公布 `session_model`。 | 使用完整制品树复跑 API key、ChatGPT 以及只读图谱对照。使用独立 HOME 和经授权的 Corust 原生配置检查 `cli_local`。 |
| `x86_64-apple-darwin` | 受管安装合约只接纳 Darwin ARM64。Intel 的 `session_model` 能力固定返回 `UnsupportedCli`，来源能力允许自备入口的 `cli_local`。 | 无制品夹具覆盖 API key 和 ChatGPT 选模拒绝，要求零上游推理。`cli_local` 的实际连接、版本及隔离仍缺原生入口证据。 |

安装合约固定归档、受审启动器、原生二进制和两个 MCP 桥接文件的 SHA-256。夹具固定的启动器摘要为 `c8100fae6241e111ef7e9d6b2db5d9374007f2c1920a0bf4f4a202ab616a6df2`。当前仓库中的启动器及两个桥接文件已静态比对摘要。归档和原生二进制的实际摘要、架构和版本留待在验收机核对。 [安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)

旧 `stream_inner` 统一拒绝绑定连接和 ACP 的组合。提交 `5fe52fb082` 接入共享授权准入，现有 Corust 0.6.0 驱动已经注册原生 Chat 协议。OneRouter 在请求私有中继上访问 `/v1/onerouter/models` 和 `/v1/onerouter/chat/completions`，后者对应上游 `/v1/chat/completions`。Corust 收到请求私有中继令牌，上游凭据由网关使用。静态排查发现共用运行器原先让工作区等于 HOME，Corust 启动器会拒绝这一布局。回归入口为 macOS Corust 使用验收 HOME 内的独立工作区。 [共享准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs) · [启动器](../../../../../patches/acp-model-source/corust-agent/launcher.py)

- ARM64 的 API key 夹具要求同一会话获得两次完整回复。第三轮取消时须关闭上游流。撤权后须拒绝续发且上游零新增推理。回环上游检查精确模型、Chat 路径、流式标志和合成认证值。
- ARM64 的 ChatGPT `gpt-6.1-sol` 使用 Responses 上游。当前绑定连接准入要求受审客户端原生协议与连接端点匹配。Corust 的 Chat 与该合同不匹配，夹具要求在选模时拒绝且零推理请求。真实账户回执独立收集。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/corust-agent.json)
- Intel 的两项夹具通过 `PUT /session/{id}/acp-model-source` 提交已选连接的模型。生产选模在解析模型、检查协议和准备启动前读取来源能力，返回 `UnsupportedCli` 的公开错误。共用运行器断言拒绝响应和零上游推理。独立单测同时固定正式 agent 可解析和选模门槛。 [驱动能力](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)
- 共用绑定运行器未装配图谱服务。只读图谱、审批与续轮另用现有 Corust 正式网关共存探针复跑，探针使用独立配置的回环供应商。它核对选中的只读工具、批准后的结果、拒绝时零下游执行，以及模型工具结果的原始 `tool_call_id`。v4 原生进程的混合工具历史回执可用于对照。绑定 API key 与图谱挂载同时启用的组合待统一回归补证。 [网关探针](../../../../../scripts/verify_acp_skill_coexistence.py) · [共存回执](../../skill-coexistence/corust-agent.md) · [混合工具回执](../../mcp-policy-audit/coexistence/corust-agent.md)

## 统一回归

在两种原生机器分别用 `rustc -vV` 确认 host。ARM64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据制品树。Intel 的拒绝场景可直接复跑，预期回执为 `artifact=unavailable`。绑定入口在每台机器预期命中 1 项，内部执行 API key 和 ChatGPT 两个隔离场景。记录实际宿主、源码版本、可用制品摘要、退出码、命中数，以及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_corust_agent -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_corust_agent_
```

共存探针使用单独的 ARM64 受审 Corust 和 RustCodeGraph，分别通过 `ACP_CORUST_REVIEWED_DIR` 和 `ACP_CORUST_GRAPH` 指定。使用该源码的原生网关作为 `--gateway-bin`。探针输出保存于验收机的私有目录，公开回执只保留协议、计数、布尔值和脱敏调用关联。

```sh
python3 scripts/verify_acp_skill_coexistence.py --agent corust-agent --gateway-bin "$ACP_GATEWAY_BIN" --output "$ACP_PRIVATE_OUTPUT"
```
