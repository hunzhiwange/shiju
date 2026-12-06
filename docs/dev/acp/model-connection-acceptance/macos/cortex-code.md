# macOS · Cortex Code 绑定模型连接

下表记录固定版制品和平台门控。Apple 芯片的订阅复验另有独立回执。 [Cortex Code 订阅回执](../../ACP验收.md#cortex-code-回执openai-订阅)

| 原生 Rust host | 固定版制品 | 当前门控及回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | Snowflake `1.2.46+175654.6f8561fd271f` 的 `darwin-arm64` 归档。归档 SHA-256 为 `76a37a37b432fa0b684d67efdaba0b2753b40d34924836a445f6597b24e665ee`，受管 v6 启动器为 `f92a402ec97d4a3d3fff7c7b34c835654d5d0e8eb658340b176ee7fe6e082dfa`。 | 完整受审安装具备 `session_model` 准入，支持原生 Chat 和绑定的 OpenAI Token Sharing Chat → Responses。 |
| `x86_64-apple-darwin` | 同版本 `darwin-amd64` 归档。静态读取已核对归档 SHA-256 `940f6853dbc9b8a57ae7cb046d589ae447d556b55be2bf8e71205bda05ea39d9`、版本文件和 x86_64 Mach-O 头。原版 `cortex` 的 SHA-256 为 `55c9d6575f78cf0a31ee239de051d312f02fe53eb85e3c62719af7c391be56a1`。 | 可通过本地路径发现原版 `cortex acp serve`。受管安装与能力门控仅覆盖 Apple 芯片，两个绑定连接预期在选模阶段按平台拒绝。原生 `cli_local` 待验。 |

[Snowflake 固定版制品清单](https://sfc-repo.snowflakecomputing.com/cortex-code-cli/a4643c4278/1.2.46%2B175654.6f8561fd271f/manifest.json) · [受审安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [平台门控与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

## 模型注入与拒绝依据

- 原版 `cortex acp serve` 的 `--model` 覆盖 Snowflake 会话模型，原版会话需要已配置的 Snowflake 连接。受审 v5 使用固定版补丁的私有 Provider，它固定模型别名、限制端点为回环 `/v1`，并在 Seatbelt 中通过 Chat Completions 推理。驱动先核对固定参数、环境和制品，再写入包含会话中继令牌的私有 `cortex-launch.json`。供应商凭据由网关在上游请求中附加。历史 Apple 芯片 v5 记录已观察到原生 `read` 结果按工具 ID 回到 Chat 续请求。 [Snowflake 原版 ACP 文档](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp) · [Cortex 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cortex.rs) · [私有 Provider 补丁](../../../../../patches/acp-model-source/cortex-code/apply.py) · [历史 v5 回执](../../skill-coexistence/cortex-code.md)
- Apple 芯片的 v6 对绑定且具备工具能力的 OpenAI 模型开放官方 Bearer Responses 路由。Chat 中继保留工具调用 ID。Cortex 受管组合为 GPT 模型保留原生 `write` 和 `edit`，由现有审批和 Seatbelt 约束。夹具在 Apple 芯片验证缺工具能力的拒绝，在 Intel 验证来源能力的拒绝。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/cortex-code.json)

## 统一回归

Apple 芯片的 API key 场景预期依次收到首轮 `read`、同一调用 ID 的工具结果、同会话第二轮以及第三轮停流共四个 Chat 请求。共用入口校验协议、准确模型、上游认证、取消后关流以及撤权后零新增推理。相对读取路径、只读审批的实际行为和撤权文本待首次原生回环核对。

Cortex 复用共用入口的独立工作区。网关工作区与会话 profile 在私有 HOME 下分开，工作区仅为此场景写入合成文件 `cortex-bound-probe.txt`。Chat 回环在工具续请求和第二轮中核对助手的 `read` 调用、同一调用 ID 的后续工具消息及其中的文件标记 `CORTEX_BOUND_TOOL_RESULT`。生产的 Seatbelt 与授权路径沿用现有实现。 [共用子进程入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [网关测试工作区](../../../../../crates/vw-agent/src/provider/connections/end_to_end_tests.rs) · [启动器目录校验](../../../../../patches/acp-model-source/cortex-code/launcher.py)

分别在两种原生主机运行 `rustc -vV`，核对固定版制品和 CLI 版本。使用无凭据的专用目录设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，按夹具路径暂存完整 v6 安装或 Intel 原版可执行文件。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_cortex_code -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_cortex_code_
```

端到端入口预期各命中 1 项、2 个隔离场景，单元用例预期 Apple 芯片 2 项、Intel 3 项。保存实际源码版本、host、制品版本及摘要、退出码、命中数和脱敏的 `acp-bound-result`、`acp-bound-runtime`。独立记录获授权的真实连接和原版 `cli_local` 私有配置对照。
