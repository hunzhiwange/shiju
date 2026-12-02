# Junie · macOS 绑定模型连接

2026-12-02 静态核对。本轮只写入回归夹具和单元测试。两种架构的实际 OS、Rust host、制品核验、命令退出码、有效断言数、上游协议与鉴权回执均待原生执行。真实账户回执待有授权的环境补充。

| Rust 目标 | Junie 26.11.2（4100.5）制品 | ShiJu 门控 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `junie-release-4100.5-macos-aarch64.zip`，归档 SHA-256 `ad103a996f0a4f5cee051f858bdf0fc33d4ee83b7c9219971d485046f084cd3c` | 仓库受审修订 `junie-4100.5-model-source-v3`，启动器 SHA-256 `e26a1a389b7ec546d88e7399ebe07624a9d0c91b7bf3c14ff4f228ff979606ae`。需通过发现、完整合约和签名核验，绑定连接回执待验。 |
| `x86_64-apple-darwin` | `junie-release-4100.5-macos-amd64.zip`，归档 SHA-256 `5c018341afb28703174a27f3a5367fd67cd9ad905377a0ad9ee4ca6568dea7b1` | 供应商提供归档。ShiJu 当前安装门控仅覆盖 Darwin arm64，Intel 缺受审清单、私有启动及同端口隔离回执。夹具无 Intel 运行时条目，单元测试固定现有拒绝。 |

[JetBrains 4100.5 制品](https://github.com/JetBrains/junie/releases/expanded_assets/4100.5) · [ShiJu 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)

受管驱动要求 `--acp=true`、受审可执行文件和具备工具调用能力的模型。启动器以 `custom:shiju` 选择私有 `OpenAICompletion` profile，发往同端口桥接的 `/v1/chat/completions`，仅使用会话中继令牌。现有 Apple 芯片技能验收曾读回 `v1:6:custom:custom:shiju` 和 Safe 模式。Junie 当前官方文档另列 BYOK 和 `OpenAIResponses`，本次固定驱动的绑定运输仍为 Chat。ShiJu 的 macOS Junie 目前关闭 `cli_local`，其隔离对照按当前合同不适用。

[Junie 自定义模型](https://junie.jetbrains.com/docs/custom-llm-models.html) · [Junie ACP 参数](https://junie.jetbrains.com/docs/parameters.html) · [既有原生技能验收](../../skill-coexistence/junie.md)

现有共享授权修复按已审 ACP 和原生认证端点准入。夹具经正式网关验证 Chat API key 的两轮回复、`agent_skill_read_doc` 调用及工具结果 ID、取消关闭上游流、撤权后零新增推理请求。工具用例请求一个不存在的合成技能，断言错误工具结果按同一 ID 回放。ChatGPT 对照使用 GPT-6.1 Sol 和 Responses 上游。当前绑定选模未启用 Chat 转 Responses，预期在选模阶段拒绝且零推理请求。这些均为预期，真实 Junie 消息位置、终止工具处理与辅助模型请求数量待核对。现有回环技能探针同时处理流式和非流式请求，公共绑定夹具当前只接受流式推理。若辅助请求实际为非流式，应由公共验收入口补上对应断言与响应。

公共验收入口当前将隔离根作为工作区。Junie 的 Seatbelt 允许写入工作区，因此回归前需让网关使用独立子工作区，并使受审制品和私有启动目录位于该工作区之外。此项归公共验收入口。

回归时先在两种原生目标执行 `rustc -vV`。Apple 芯片按正式安装合同准备无凭据的 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，并核验签名包及版本。定向集成入口预期命中 1 项。Intel 补齐受审条件前只运行对应门控单元测试。回执保留源码版本、实际退出码、请求协议、有效断言数及布尔鉴权结果。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime junie_macos_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_junie -- --ignored --exact --nocapture
```
