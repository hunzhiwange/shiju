# Harn macOS 模型连接静态记录

Apple 芯片回归用例最初基于 `8cafa907b4`，本次沿用 `20f8c0ed88` 的无制品接线补齐 Intel 用例。未运行 Cargo、单元测试或原生验收，实际执行 0 项。真实账户待获授权后另验。

| 原生目标 | 当前生产合同 | 待验证据 |
| --- | --- | --- |
| `aarch64-apple-darwin` | Harn 0.10.201，受审 v5 入口为 `config/acp-runtime/harn-0.10.201-model-source-v5/harn`，合同 SHA-256 为 `07879ddb4fd301879e85863a091a1bad26cfaa0cd3274f3d450f570f67a62521`。入口无参数，原生引擎按构建回执核对摘要。安装审查通过后可选 `session_model`。 | 受审启动、已选 API key 的 Chat Completions 回环、续轮、取消、撤权和 ChatGPT 拒绝。 |
| `x86_64-apple-darwin` | 受管安装限 Darwin arm64。Intel 上的 API key 和 ChatGPT 模拟连接均预期在生产选模入口以 `UnsupportedCli` 拒绝，推理上游零请求。无制品夹具已登记。 | 原生执行网关负向用例和门控单测。正向启动仍受架构门控，且缺 Intel 受审制品和隔离回执。 |

两种架构的能力表均关闭 Harn 的 `cli_local`。受审驱动拒绝自定义参数、环境和工作区祖先目录中的 `harn.toml` 或 `.env`，用私有目录写入选中 Provider、隔离状态和 pipeline。Harn 向回环中继发送会话令牌，请求 `/v1/chat/completions`，网关向上游发送已选连接的凭据。 [能力门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Harn 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs) · [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)

旧准入统一拒绝带连接绑定的 ACP 模型。当前共享路径按受审驱动的原生协议要求文本、流式和工具能力。Harn 的原生协议为 Chat，故已授权 API key 的 Chat Completions 路径作为正向用例。当前 ChatGPT 连接提供 Responses 合同，Harn 组合预期在选模阶段拒绝，推理上游零请求。正向夹具沿用历史 Harn 回执的 16,384 输出 token 上限，检查两轮回复、`read_file` 结果与同一调用 ID、取消时上游流关闭、撤权后零新增请求。首次原生运行须确认工具消息位置和撤权拒绝文本。历史技能共存回执提供制品与协议依据，本次绑定连接的结果待验。 [共享准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [历史 Harn v5 回执](../../skill-coexistence/harn.md#受管-v5-源码接入) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/harn.json)

Intel 上，`PUT /session/{session_id}/acp-model-source` 在读取所选模型、检查协议及准备启动前检查 `session_model` 能力。两种连接均断言平台拒绝文案「当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体」及零推理请求，网关用例在选模时结束。门控单测还检查生产能力校验器在 Intel 上拒绝 `cli_local`。 [选模实现](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [网关断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

## 统一回归入口

两种架构都先用 `rustc -vV` 记录原生 host，再执行同一生产网关用例，每台机器预期命中 1 项。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的受审安装目录树。Intel 无须提供制品目录。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_harn -- --ignored --exact --nocapture
```

Intel 另执行门控单测，预期命中 1 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_harn_intel_keeps_both_model_sources_gated
```

分别保存执行源码、原生 host、退出码及实际命中数。Apple 芯片记录受审制品版本和摘要，以及脱敏的协议、认证、取消、撤权与零推理拒绝结果。Intel 记录两次选模拒绝及零推理请求。真实账户验收须使用获授权的私有环境。
