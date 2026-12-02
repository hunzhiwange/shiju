# GitHub Copilot macOS 模型连接静态记录

源码基线为 `61915d17af`。本轮只核对源码、制品和用例，Cargo、原生回环和真实账户验收均未运行。实际执行用例数为 0，Rust host、退出码、请求协议和认证结果待采集。

| 原生目标 | 制品和生产门控 | 回归覆盖 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `@github/copilot` 与 `@github/copilot-darwin-arm64` 1.0.105。当前网关使用 `copilot-1.0.105-model-source-v2`，启动入口指向 `embedded/index.js`。入口 SHA-256 为 `19f4cb854302397bdd880f5cde12ed069d373a630dce3f09a60e62b8ac8fcc4c`。本机静态读取的 v1 入口同摘要，当前受审 v2 安装树仍需准备。 | 正式 Chat 入口的 BYOK 回复、`view` 工具结果及调用 ID 的续轮回放、取消与撤权。原生 Responses API key 和 ChatGPT GPT-6.1 Sol 均预期在选模阶段拒绝，推理请求为零。 |
| `x86_64-apple-darwin` | 从 npm 固定版归档静态校验 `@github/copilot-darwin-x64` 1.0.105 的完整性、Mach-O 架构及 `copilot` 文件 SHA-256 `83e8dfacc3e79e55e4ab723edaf5b9a38d83aec85e9e115a131b973c98265801`。原生入口用于平台门控对照，仓库受管的 Darwin 制品使用 arm64 提取版。 | API key 与 ChatGPT 的客户端选模均预期在平台门控被拒，推理请求为零。原生 `cli_local` 的运行待验。 |

旧 `stream_inner` 对 ACP 的绑定连接统一拒绝。现有共享准入按宿主、驱动协议和连接授权判断，正式启动继续校验受管制品。Copilot 的 BYOK 启动要求模型支持工具和 temperature，并以私有 `COPILOT_HOME` 写入绑定模型和可撤销的中继令牌。已编写的驱动单测覆盖 Messages 配置和两种 Responses 声明的拒绝。Messages 的原生两轮、认证和回放仍待验。ChatGPT 连接使用 Responses，当前固定驱动仍明确限制该组合。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议与平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [BYOK 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/copilot.rs) · [受管制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Intel npm 制品](https://registry.npmjs.org/@github%2Fcopilot-darwin-x64/1.0.105)

回环夹具以合成 API key 走网关连接选择、会话选模及正式聊天入口。正向用例预期只向 `/v1/chat/completions` 发送四次已认证请求，校验 `view` 读取的隔离工作区 `models.json` 内容与同一工具调用 ID。第三轮挂起流用于取消，随后撤销连接并确认原会话续发的推理请求数不变。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/copilot.json)

`cli_local` 应分别对照原生 BYOK 和获授权的 GitHub 本机登录。BYOK 用隔离 `COPILOT_HOME` 的 `providers.json`、`settings.json` 与回环模型，确认网关选模不覆盖 Copilot 的本地模型。GitHub 登录使用单独授权的私有会话。既有 Apple 芯片记录只提供历史 Chat 模型来源回执，本轮未使用真实账户。 [固定版模型来源验收](../../../../shiju/acp-model-source/evidence/copilot.md) · [GitHub BYOK 配置说明](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-llm-models)

## 统一回归

两种架构分别运行 `rustc -vV`，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向各自无账号材料的安装树。Apple 芯片使用当前正式安装入口准备 v2 树，置于夹具的 `config/acp-runtime` 路径，保留 npm 内部相对链接，并在 `bin/node` 准备对应架构的 Node。Intel 将固定版原生二进制置于 `bin/copilot`。先核对宿主、CLI 版本和制品摘要，再执行以下命令。每个架构预计分别命中一项单测和一项原生集成测试。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_model_source_copilot_native_messages_and_unreviewed_responses
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_copilot -- --ignored --exact --nocapture
```

保存实际源码版本、Rust host、制品版本及摘要、退出码、用例数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。将回环和真实账户回执分别记录。
