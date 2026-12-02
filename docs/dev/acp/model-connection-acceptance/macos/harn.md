# Harn macOS 模型连接静态记录

本轮在源码基线 `8cafa907b4` 上编写回归用例。红灯、绿灯和原生验收留待统一回归，实际运行 0 项。两种架构的 Rust host、进程退出码、运行时版本与摘要、请求协议和认证布尔值均待采集。真实账户待获授权后另验。

| 原生目标 | 当前生产合同 | 待验证据 |
| --- | --- | --- |
| `aarch64-apple-darwin` | Harn 0.10.201，受审 v5 入口为 `config/acp-runtime/harn-0.10.201-model-source-v5/harn`，合同 SHA-256 为 `07879ddb4fd301879e85863a091a1bad26cfaa0cd3274f3d450f570f67a62521`。入口无参数，原生引擎按构建回执核对摘要。安装审查通过后可选 `session_model`。 | 受审启动、已选 API key 的 Chat Completions 回环、续轮、取消、撤权和 ChatGPT 拒绝。 |
| `x86_64-apple-darwin` | 安装器只接受 Darwin arm64，当前缺 Intel 受审启动器与引擎构建回执。生产能力门控拒绝 `session_model`。 | 用定向单测确认当前拒绝。Intel 正向回环随受审制品补验。 |

两种架构的能力表均关闭 Harn 的 `cli_local`。受审驱动拒绝自定义参数、环境和工作区祖先目录中的 `harn.toml` 或 `.env`，用私有目录写入选中 Provider、隔离状态和 pipeline。Harn 向回环中继发送会话令牌，请求 `/v1/chat/completions`，网关向上游发送已选连接的凭据。 [能力门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Harn 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs) · [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)

旧准入统一拒绝带连接绑定的 ACP 模型。当前共享路径按受审驱动的原生协议要求文本、流式和工具能力。Harn 的原生协议为 Chat，故已授权 API key 的 Chat Completions 路径作为正向用例。当前 ChatGPT 连接提供 Responses 合同，Harn 组合预期在选模阶段拒绝，推理上游零请求。正向夹具沿用历史 Harn 回执的 16,384 输出 token 上限，检查两轮回复、`read_file` 结果与同一调用 ID、取消时上游流关闭、撤权后零新增请求。首次原生运行须确认工具消息位置和撤权拒绝文本。历史技能共存回执提供制品与协议依据，本次绑定连接的结果待验。 [共享准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [历史 Harn v5 回执](../../skill-coexistence/harn.md#受管-v5-源码接入) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/harn.json)

## 统一回归入口

两种架构都先用 `rustc -vV` 记录原生 host。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的受审安装目录树，执行已登记的生产网关用例。该用例预期命中 1 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_harn -- --ignored --exact --nocapture
```

Intel 当前执行门控回归，预期命中 1 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_harn_intel_keeps_both_model_sources_gated
```

分别保存执行源码、原生 host、受审制品版本和摘要、退出码及实际命中数。Apple 芯片另收集脱敏的协议、认证、取消、撤权与零推理拒绝结果。真实账户验收须使用获授权的私有环境。
