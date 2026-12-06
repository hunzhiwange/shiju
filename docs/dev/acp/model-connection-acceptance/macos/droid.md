# Factory Droid · macOS 绑定模型连接

2026-12-06 在 Darwin arm64 使用已选中的 OpenAI 订阅实测工具续轮和编辑器创建。原生 API key 回环与 Intel 选模对照待验。 [订阅回执](../ACP验收.md#factory-droid-回执openai-订阅)

| 原生 Rust host | 固定制品与当前门控 | 绑定回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受管 Factory Droid 1.9.0，入口为 `droid exec --output-format acp`。优先使用 `droid-1.9.0-model-source-v2/droid`，固定摘要为 `0858a4f7411b0159780246598fc6170a17d695556e4da66ab939bff82b58050b`。注册表在 v2 缺失时允许按原版摘要查找 v1。受限桌面入口要求 v2。 | API key 原生 Chat 保留工具续轮、取消和撤权回环。当前 OpenAI token sharing 连接的 `gpt-6.2-sol` 已实测从 Chat 转为 Responses。未获批准的 Responses 连接在选模阶段拒绝。 |
| `x86_64-apple-darwin` | 仓库受审 macOS 合约只固定 Darwin arm64 制品。Intel 的 `session_model` 门控关闭，注册表另保留 `cli_local` 来源。Intel 原生制品的版本、摘要、启动和本地配置隔离待补。 | 无需暂存或启动 CLI，API key 和 ChatGPT 两个分支都应在选模阶段按平台拒绝且无推理请求。 |

[受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [平台及协议门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

Droid 使用 `generic-chat-completion-api`。官方订阅链路使用绑定的 token sharing 凭据，移除 Droid 固定发送的采样默认值，并按连接修订、历史前缀和调用顺序匹配 Droid 重编号的工具 ID。驱动把默认模型与规划模型固定到会话私有的 `settings.json`，该文件只持有回环中继令牌。Factory Home、Airgap、禁用钥匙串和动态配置沿用既有驱动。原有审批路径要求受限桌面会话使用受审制品、`ApproveReads` 和工具沙箱。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Droid 启动驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/droid.rs) · [桌面权限分支](../../../../../crates/libs/llm-runtime/src/acp/request.rs)

历史 Darwin arm64 探针已用同一 v2 制品观测到原生 Chat 和 `Read` 的结果续轮，并记录了 Droid 序列化工具历史时会重写调用 ID。绑定夹具使用独立工作目录和合成文件，按回放中的非空调用 ID 关联 `Read` 与结果，再检查同一会话的第二轮。模型显式声明推理能力，以匹配历史记录中的 `reasoning_effort`。回环预期收到四个经合成 API key 认证的推理请求，挂起流由网关取消，撤权后的推理计数须保持不变。历史探针与当前绑定场景的原生结果分别留证。 [历史回执](../../skill-coexistence/droid.md) · [工具相关性探针](../../../../../scripts/acp_skill_coexistence/droid.py) · [绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/droid.json)

## 统一回归

分别用 `rustc -vV` 确认两种原生宿主。在 Apple 芯片机器用 `droid --version`、`shasum -a 256` 和 `codesign --verify` 核对 v2 制品，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向只含受审运行材料的专用目录，制品相对路径为 `config/acp-runtime/droid-1.9.0-model-source-v2/droid`。Intel 选模对照无需制品。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_droid -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound::droid_macos::droid_macos_fixture_resolves_native_read_and_requires_only_selection_on_intel -- --exact
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact
```

端到端命令每种架构预期命中 1 项和 2 个隔离场景，记录实际源码版本、退出码、有效测试数及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。原生 `cli_local` 对照用独立无共享资料的 Factory 配置与已核对的本机制品，确认其模型请求沿原生配置发出。带真实账户的请求仅在已授权私有环境补验。
