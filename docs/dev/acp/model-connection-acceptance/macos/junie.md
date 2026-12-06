# Junie · macOS 绑定模型连接

2026-12-02 静态核对。本轮只写入回归夹具和单元测试。两种架构的实际 OS、Rust host、制品核验、命令退出码、有效断言数、上游协议与鉴权回执均待原生执行。真实账户回执待有授权的环境补充。

| Rust 目标 | Junie 26.11.2（4100.5）制品 | ShiJu 门控 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `junie-release-4100.5-macos-aarch64.zip`，归档 SHA-256 `ad103a996f0a4f5cee051f858bdf0fc33d4ee83b7c9219971d485046f084cd3c` | 仓库受审修订 `junie-4100.5-model-source-v3`，启动器 SHA-256 `e26a1a389b7ec546d88e7399ebe07624a9d0c91b7bf3c14ff4f228ff979606ae`。需通过发现、完整合约和签名核验，绑定连接回执待验。 |
| `x86_64-apple-darwin` | `junie-release-4100.5-macos-amd64.zip`，归档 SHA-256 `5c018341afb28703174a27f3a5367fd67cd9ad905377a0ad9ee4ca6568dea7b1` | 生产能力表按架构拒绝 `session_model`。无制品网关夹具覆盖 API key 和 ChatGPT，预期均在选模阶段拒绝且上游零推理请求。待原生回归。 |

[JetBrains 4100.5 制品](https://github.com/JetBrains/junie/releases/expanded_assets/4100.5) · [ShiJu 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json)

受管驱动要求 `--acp=true`、受审可执行文件和具备工具调用能力的模型。启动器以 `custom:shiju` 选择私有 `OpenAICompletion` profile，发往同端口桥接的 `/v1/chat/completions`，仅使用会话中继令牌。现有 Apple 芯片技能验收曾读回 `v1:6:custom:custom:shiju` 和 Safe 模式。Junie 当前官方文档另列 BYOK 和 `OpenAIResponses`，本次固定驱动的绑定运输仍为 Chat。ShiJu 的 macOS Junie 目前关闭 `cli_local`，其隔离对照按当前合同不适用。

[Junie 自定义模型](https://junie.jetbrains.com/docs/custom-llm-models.html) · [Junie ACP 参数](https://junie.jetbrains.com/docs/parameters.html) · [既有原生技能验收](../../skill-coexistence/junie.md)

现有共享授权修复按已审 ACP 和原生认证端点准入。夹具经正式网关验证 Chat API key 的两轮回复、`agent_skill_read_doc` 调用及工具结果 ID、取消关闭上游流、撤权后零新增推理请求。工具用例请求一个不存在的合成技能，断言错误工具结果按同一 ID 回放。ChatGPT 对照使用 GPT-6.1 Sol 和 Responses 上游。macOS ARM 的 ChatGPT 对照检查选模准入。受审驱动经绑定的官方 Bearer 中继连接 Responses。原生探针确认 Junie 的辅助请求和主工具请求使用非流式 Chat，中继聚合 Responses 事件后返回 Chat JSON。中继只移除受审版本发送的固定用户标记、采样种子、单候选值和文本命令结束符，继续校验工具历史。

Intel 两例通过 `PUT /session/{id}/acp-model-source` 提交已选连接。生产选模在解析模型、检查协议和启动适配器之前调用 `validate_source_capability`，将 `UnsupportedCli` 映射为公开的平台拒绝。共有验收入口断言网关拒绝及零推理请求，Intel 单元用例覆盖同一能力校验。若后续支持 Intel 受管启动，仍需补查受审清单、私有启动及同端口隔离。

任务 136 已接通无制品拒绝入口，并将网关 HOME 与聊天工作区设为暂存根下的两个同级目录。受审应用与启动根位于 HOME。Junie 的 Seatbelt 允许写入工作区和私有状态目录，工作区授权因此避开受审应用与其余启动文件。 [Junie 启动器](../../../../../patches/acp-model-source/junie/launcher.py) · [共有夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

回归时先在两种原生目标执行 `rustc -vV`。每个架构的定向集成入口预期命中 1 项。Intel 用例预期生成两条选模拒绝回执。Apple 芯片按正式安装合同准备无凭据的 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，核验签名包及版本。回执保留源码版本、实际退出码、有效断言数及已触发请求的协议和布尔鉴权结果。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime junie_macos_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_junie -- --ignored --exact --nocapture
```

2026-12-07 在 Apple 芯片开发网关使用真实 OpenAI 订阅完成编辑器验收。选模和中继定向测试各通过 1 项，macOS 绑定连接组合夹具仍待运行。 [订阅回执](../../ACP验收.md#junie-回执openai-订阅)
