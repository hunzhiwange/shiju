# MiMo Code · macOS 绑定模型连接

2026-12-02 静态核对。绑定连接的红灯、绿灯、两种架构的本机验收及真实账户请求均待执行。

| Rust host | 制品与门控 | 绑定连接回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 MiMo Code 0.1.17，修订 `mimo-code-0.1.17-model-source-v1`，仓库安装合约固定 Darwin arm64 Bun。夹具的可执行文件摘要来自既有原生技能验收。 | 待回归。本轮未核验制品或执行任何请求。 |
| `x86_64-apple-darwin` | 生产能力表在发现受审制品前就以架构为条件拒绝 `session_model`。`cli_local` 仍有独立能力。 | 已写无制品网关夹具。API key 和 ChatGPT 均预期在选模阶段返回平台拒绝，上游零推理请求。待回归。 |

受管驱动核验 `acp` 启动参数和构建收据，以隔离配置将 `@ai-sdk/openai-compatible` 指向私有回环 `/v1`。实际客户端端点为 `/v1/chat/completions`，只传会话中继令牌。原生技能与选集沿用既有策略，`cli_local` 使用主机自己的配置。

正向夹具使用合成授权的 API key 和 Chat 上游。它要求同一会话内完成两轮，回放 `read` 的助手调用 ID 和对应工具 ID，确认取消关闭上游流，并在撤权后拒绝续轮且零新增推理请求。ChatGPT 对照使用 GPT-6.1 Sol 和 Responses 上游。当前绑定连接准入按客户端原生协议选择端点，未授权 Chat→Responses 转换，夹具要求在选模阶段拒绝且上游零推理请求。此结论来自当前生产选模规则。共享准入改变时，复跑前须更新该对照的合同预期。

Intel 夹具通过 `PUT /session/{id}/acp-model-source` 提交两个已选连接。生产选模在解析模型、选择协议和准备启动前执行 `validate_source_capability`，将 `UnsupportedCli` 映射为公开错误。两例均由公共验收入口断言 HTTP 拒绝和零推理请求。另有 Intel 专用单元用例覆盖同一能力校验。

任务 136 已提供独立工作区接线和无制品拒绝入口。当前 `fixture_workspace` 对 MiMo 仍返回暂存根。Apple 芯片的受审可执行文件与私有临时目录因此位于聊天工作区内，触发 MiMo 的重叠检查。Apple 芯片仍需要公共验收入口为 MiMo 选择独立工作区。

回归时分别用 `rustc -vV` 核对原生目标，再运行以下命令。每个架构命中 1 项。Intel 用例可直接复跑，预期生成两条选模拒绝回执。Apple 芯片需先接好独立工作区，并将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向包含受审二进制与构建收据的专用目录。记录实际主机、源码版本、退出码、布尔回执和适用的制品元数据。Apple 芯片还需核对工具回放的消息位置、撤权拒绝及辅助请求行为。真实账户及 `cli_local` 隔离对照需单独回归。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_mimo_code -- --ignored --exact --nocapture
```

[现有原生技能验收](../../skill-coexistence/mimo-code.md) · [验收夹具约定](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/README.md)
