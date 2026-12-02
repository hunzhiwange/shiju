# MiMo Code · macOS 绑定模型连接

2026-12-03 接续静态核对，任务状态为待回归。正式驱动、双架构夹具、Intel 来源能力单元用例和隔离布局合同均已编写；未发现剩余实施缺口。绑定连接的红灯、绿灯、两种架构的本机验收及真实账户请求均待执行。

| Rust host | 制品与门控 | 绑定连接回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 MiMo Code 0.1.17，修订 `mimo-code-0.1.17-model-source-v1`，仓库安装合约固定 Darwin arm64 Bun。夹具的可执行文件摘要来自既有原生技能验收。 | 夹具和隔离接线已齐。当前环境待提供与夹具摘要匹配的可执行文件及构建收据，之后执行原生回归。 |
| `x86_64-apple-darwin` | 生产能力表在发现受审制品前就以架构为条件拒绝 `session_model`。`cli_local` 仍有独立能力。 | 已写无制品网关夹具。API key 和 ChatGPT 均预期在选模阶段返回平台拒绝，上游零推理请求。待回归。 |

受管驱动核验 `acp` 启动参数和构建收据，以隔离配置将 `@ai-sdk/openai-compatible` 指向私有回环 `/v1`。实际客户端端点为 `/v1/chat/completions`，只传会话中继令牌。原生技能与选集沿用既有策略，`cli_local` 使用主机自己的配置。

正向夹具使用合成授权的 API key 和 Chat 上游。它要求同一会话内完成两轮，回放 `read` 的助手调用 ID 和对应工具 ID，确认取消关闭上游流，并在撤权后拒绝续轮且零新增推理请求。ChatGPT 对照使用 GPT-6.1 Sol 和 Responses 上游。当前绑定连接准入按客户端原生协议选择端点，未授权 Chat→Responses 转换，夹具要求在选模阶段拒绝且上游零推理请求。此结论来自当前生产选模规则。共享准入改变时，复跑前须更新该对照的合同预期。

Intel 夹具通过 `PUT /session/{id}/acp-model-source` 提交两个已选连接。生产选模在解析模型、选择协议和准备启动前执行 `validate_source_capability`，将 `UnsupportedCli` 映射为公开错误。两例均由公共验收入口断言 HTTP 拒绝和零推理请求。另有 Intel 专用单元用例覆盖同一能力校验。

任务 136 的 `18026bb05c` 将网关 HOME 与聊天工作区设为暂存根下的两个同级目录。受审可执行文件、配置和私有启动临时目录均位于 HOME，满足 MiMo 驱动的路径重叠检查。共有夹具合同覆盖工作目录和关键环境变量。 [MiMo 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs) · [共有夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

本轮未设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，默认受管目录 `~/.local/share/shiju/acp-runtime/mimo-code-0.1.17-model-source-v1` 不存在；在仓库 target、`/tmp` 和 `~/.shiju` 中未找到完整文件对。这是 ARM64 原生回归所缺的输入，不影响已完成的实施及 Intel 无制品拒绝分支；不据此放宽生产门槛。ARM64 回归需在该环境变量指定的无凭据目录中提供 `config/acp-runtime/mimo-code-0.1.17-model-source-v1/mimo` 和同目录的 `build-receipt.json`。可执行文件须匹配夹具中的 SHA-256。

回归时分别用 `rustc -vV` 核对原生目标，再运行以下命令。每个架构预期命中 1 项。Intel 用例预期生成两条选模拒绝回执，可独立复跑。记录实际主机、源码版本、退出码、布尔回执和适用的制品元数据。Apple 芯片还需核对工具回放的消息位置、撤权拒绝及辅助请求行为。真实账户及 `cli_local` 隔离对照需单独回归。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_mimo_code -- --ignored --exact --nocapture
```

[现有原生技能验收](../../skill-coexistence/mimo-code.md) · [验收夹具约定](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/README.md)

本轮按 `do-task-plans-speed` 未执行 Cargo、单元测试或实机验收。上述结论仅来自源码与文件存在性核对，未产生新的运行回执；下一步在统一回归中分别补齐两种原生架构及真实账户、`cli_local` 对照。
