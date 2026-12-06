# Goose · macOS 绑定模型连接

2026-12-02 静态记录。已编写并接入双架构夹具。本轮未执行 Cargo 检查、编译、单元测试、红绿灯或原生运行，实际测试数为 0。当前 OS、Rust host、进程版本与退出码、推理计数、认证布尔值及真实账户回执均待采集。

| Native Rust host | 制品与现有门控 | 夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审入口为 `goose acp`，安装修订 `goose-v1.57.0-model-source-v2`。夹具引用历史共存记录中的 v2 二进制 SHA-256 `8363c881ea296ddf1500d704903a3b93c1ca1ca09d9721079a181b04795f110b`。正式发现检查相邻 `build-receipt.json` 的版本、固定源码和补丁摘要及实际二进制摘要。 | API key 路径经已认证的 Chat 中继完成两轮、工具审批与同 ID 结果回放，随后取消及撤权。未获准转换的 Responses API key 连接在选模阶段拒绝，推理零请求。 |
| `x86_64-apple-darwin` | 官方原版 `goose-x86_64-apple-darwin.tar.gz` 可用。静态校对发布归档 SHA-256 `5ad5594246841c759b34966e09ca421c09151b589183a8f1720e15e8395834ae`，包内 x86_64 Mach-O `goose` 的 SHA-256 为 `03fc79150f2bc3b9590958fc4d8f6343b4f7339c31dcd1a9b94d380ffb41848f`。受管安装与 `session_model` 发布限 Darwin arm64，当前没有 Intel 受审 v2 制品。 | 两种绑定连接均在选模阶段按平台拒绝，推理零请求。原版 `cli_local` 使用独立的原生配置与账户，待原生验证。 |

[固定上游发布](https://github.com/aaif-goose/goose/releases/tag/v1.57.0) · [安装合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史 ARM64 v2 共存回执](../../skill-coexistence/goose.md)

旧流入口曾统一拒绝已绑定连接，共享提交 `5fe52fb082` 改为检查受审平台及所选模型的协议和认证。Goose 驱动要求固定 `acp` 参数与私有 HTTP 回环端点，添加 `--shiju-model-source` 锁定模型，配置 OpenAI Chat Completions 路径，并只下发会话中继令牌。

2026-12-06 的 Darwin arm64 订阅复验接入官方 OpenAI Chat → Responses 中继。中继按已绑定模型的能力校验推理强度，保留经验证的加密推理历史和工具结果。具体运行结果见 [Goose 订阅回执](../../ACP验收.md#goose-回执openai-订阅)。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Goose 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/goose.rs)

回环使用真实网关与 Goose，替换授权和推理远端。仅为当前会话中参数完全匹配的无副作用 `shell` 打印操作提交一次性审批，同时核对模型前后两轮中的工具调用及结果 ID。取消轮保持上游流打开，等待网关确认取消并观察上游断流。撤权后再次发送，要求返回拒绝且推理次数不变。已知原生命名与工具标题辅助请求独立计数，要求同一模型、Chat 端点和认证；拒绝场景依然要求零推理请求。辅助调用的时序和实际调用数待原生回归。历史模型来源测试包含独立 `cli_local` 回环，仍需补验当前版本和已授权的真实账户。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/goose.json) · [工具审批和辅助请求](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests/goose_macos.rs) · [历史模型来源回执](../../../../shiju/acp-model-source/evidence/goose.md) · [上游会话命名](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/session/session_naming.rs) · [上游工具标题](https://github.com/aaif-goose/goose/blob/v1.57.0/crates/goose/src/tool_call_labels.rs)

## 统一回归

分别在两个原生主机以 `rustc -vV` 核对 host，记录 OS、源码版本、`goose --version` 和制品摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据的暂存树。Apple 芯片按夹具路径同时放入受审二进制及原安装回执，Intel 将官方原版二进制放入 `bin/goose`。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_goose -- --ignored --exact --nocapture
```

使用对应源码复现红灯或运行绿灯，每个架构预期精确命中一项，覆盖两个隔离场景。记录退出码、实际命中数以及脱敏的 `acp-bound-runtime`、`acp-bound-result`。Apple 芯片另运行两项夹具单测。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib --features model-connection-test-support goose_fixture_
```
