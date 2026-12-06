# Autohand Code macOS 模型连接

下表列出各架构的制品和准入条件。Apple 芯片的订阅实测见 [Autohand Code 回执](../../ACP验收.md#autohand-code-回执openai-订阅)。

| 原生目标 | 制品与启动条件 | 绑定连接预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 Autohand 0.9.11 v1、Apple 芯片原生 Node.js ≥22，以 `autohand --acp` 启动。已有同版本的历史 ACP 与 Chat 回执。 | 支持工具调用与温度参数的 Chat 模型进入私有中继。已绑定的官方 OpenAI ChatGPT Token Sharing 连接可经 Chat → Responses 私有中继。Responses 型 API key 连接在选模时拒绝。 |
| `x86_64-apple-darwin` | 安装器走官方 CLI 本地分支。Intel 原生 Node.js、固定 npm CLI 及网关发现回执待采集。 | 两种绑定连接均在平台门控拒绝，上游推理请求为零。保留 `cli_local` 对照。 |

Apple 芯片受管入口为 `config/acp-runtime/autohand-0.9.11-model-source-v1/node_modules/.bin/autohand`。Intel 原生入口为 `bin/autohand`。两者均解析到固定 npm 包的 `dist/index.js`，SHA-256 为 `339bdb0c8f4f8b7f9076108434d910b2cd5e14f2593b48c0e5858e04e91950eb`。受管发现校验合同列出的四个文件。 [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史受管制品回执](../../skill-coexistence/autohand.md#固定受管补丁)

旧 `stream_inner` 统一拒绝 ACP 绑定连接。共享改动以受审驱动、模型能力和原生协议执行准入。当前 Autohand 按 Chat Completions 连接。静态追踪还发现 macOS 默认命令携带 npm 安装变量，在绑定启动的环境校验阶段失败。修复后，安装变量只附在 npx 回退，绑定启动仍要求已验证的制品和私有环境。 [绑定连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [启动规格](../../../../../crates/libs/acp-agent-registry/src/agent_registry.rs) · [协议与发布门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

订阅中继接收 AutoHand 的 Chat 请求。非流式调用由网关缓冲订阅 Responses 流后返回 Chat JSON。网关验证工具结果中的名称是否与原调用 ID 对应，再按该 ID 传递工具历史。采样由订阅端控制。

AutoHand 原生 ACP 从 `AUTOHAND_HOME/sessions` 加载会话。Apple 芯片上的受管驱动将该原生历史目录留在按租户、项目、会话和模型划分的私有状态目录。每次启动重新创建私有 Chat 配置与中继令牌，撤除启动配置时令牌失效。源自已选供应商的凭据由网关持有。回环夹具预期首轮执行只读 `tool_search`，按同一工具 ID 断言结果与第二轮历史。取消场景核对上游流关闭。撤权后重发须拒绝且上游请求数保持四次。 [Autohand 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/autohand.rs) · [双架构回环夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/autohand.json)

## 统一回归

两种架构各以 `rustc -vV` 核对原生宿主，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的专用目录并准备原生 `bin/node`。Apple 芯片另准备完整受管安装树，Intel 将官方 CLI 及依赖放在专用 `bin` 内，确保 `bin/autohand` 为指向同一目录树内 npm 入口的相对链接。集成命令预期每台宿主命中一个登记用例，每个连接场景使用独立安装副本。驱动历史与令牌单测只在 Apple 芯片运行。另以私有 HOME 和 AutoHand 自有配置验证 `cli_local` 的原生来源。真实账户须在获授权环境另行取证。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p acp-agent-registry --lib agent_registry::agent_registry_tests::macos_autohand_keeps_npm_flags_on_install_fallback_only -- --exact
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_autohand_reuses_private_history_with_a_fresh_relay
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_autohand -- --ignored --exact --nocapture
```

分别记录源码版本、实际 Rust host、Autohand 与 Node.js 版本、制品摘要、退出码及测试数。回环保留脱敏的 `acp-bound-runtime` 和 `acp-bound-result`，以实际原生回执更新能力结论。
