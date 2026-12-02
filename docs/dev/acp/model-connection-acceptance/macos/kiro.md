# Kiro macOS 模型连接静态记录

2026-12-02 静态核对。Cargo、红灯、绿灯和原生验收均未执行，运行用例数为 0。实际 Rust host、CLI 版本、制品摘要、退出码、请求协议和认证布尔值待采集。真实账户回执待在获授权环境单独采集。

| 原生目标 | 制品和门控 | 绑定连接回归 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 固定 Kiro 3.0.0，受管入口 `config/acp-runtime/kiro-3.0.0-model-source-v2/kiro-cli`，入口 SHA-256 为 `184699ab81f2df5649a89f8036678ff682fbf881689e6273c09afecdfabd29e8`。启动校验受审入口、原生二进制、随包 Node 和打补丁的 V3 引擎。 | 原生 Responses API key 与合成 ChatGPT OAuth 两个正向对照，另有 Messages 选模拒绝。 |
| `x86_64-apple-darwin` | 官方 3.0.0 归档名含 universal，现有受管安装器、引擎补丁合同和 `session_model` 能力按 Darwin arm64 门控。Intel 缺少独立受审安装树和原生回执。 | 两种 Responses 连接均预期在选模阶段拒绝，推理上游零请求。平台门控用例无需安装 Kiro。独立核验原生制品架构和 `cli_local` 会话。 |

旧 `stream_inner` 统一拒绝 ACP 使用绑定连接。共享准入现按宿主门控、模型工具能力和授权端点匹配判断。Kiro 固定客户端协议为 Responses，通过 `acp --agent-engine v3 --auth-method cli` 启动。私有 `KIRO_HOME` 固定所选模型，`KIRO_API_KEY` 只接收会话中继能力。控制面启用 V3 的 Responses 路径，中继验证模型锁并移除 Kiro 会话归因字段后调用授权端点。本卡沿用该驱动与门控。 [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kiro.rs) · [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)

Apple 芯片上的两个正向场景从网关选模进入正式聊天。预期分别向 `/v1/responses` 发送四次已认证的流式模型请求。首轮通过 `read_file` 读取隔离工作区探针，续轮核对同一调用 ID、工具名和读取结果。第三个提示用于取消挂起的上游流，撤权后再次发送应被拒绝且推理请求数保持不变。ChatGPT 对照使用 GPT-6.1 Sol、合成 OAuth 刷新和 `store: false`，并以订阅路由使用的 `shiju` 工具命名空间发出调用。实际工具回放形状、SSE 终帧、取消与拒绝阶段均待原生验证。Messages 的拒绝预期来自当前同协议准入。 [绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/kiro.json)

历史 Darwin arm64 回执已分别覆盖 V3 Responses 和隔离的本机模型来源。该回执使用非本卡的连接配置。复验 `cli_local` 时单独准备受授权的 Kiro 配置、私有 `KIRO_HOME` 和 `KIRO_RUNTIME_DIR`，核对本机模型及工具续轮，并确认网关的模型选择未覆盖本机选择。Intel 对照须先按原生制品核验入口和运行时。 [历史模型来源回执](../../../../shiju/acp-model-source/evidence/kiro.md)

## 统一回归

分别在两种原生架构执行 `rustc -vV`。Apple 芯片用正式安装入口准备固定版运行时，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无账户材料的安装树。先复核 CLI 版本、入口和随包组件摘要，再执行下列命令。有效测试数预计各为 1。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound::kiro_macos::kiro_macos_fixture_binds_read_to_the_isolated_workspace -- --exact
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_connection_fixture_contract -- --exact
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_kiro -- --ignored --exact --nocapture
```

保存实际源码版本、原生宿主、制品版本与摘要、退出码和命中数，以及脱敏的 `acp-bound-runtime` 与 `acp-bound-result`。Intel 平台门控、原生回环与真实账号回执分别记录。
