# MiMo Code · macOS 绑定模型连接

2026-12-02 静态核对。绑定连接的红灯、绿灯、两种架构的本机验收及真实账户请求均待执行。

| Rust host | 制品与门控 | 绑定连接回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 MiMo Code 0.1.17，修订 `mimo-code-0.1.17-model-source-v1`，仓库安装合约固定 Darwin arm64 Bun。夹具的可执行文件摘要来自既有原生技能验收。 | 待回归。本轮未核验制品或执行任何请求。 |
| `x86_64-apple-darwin` | 缺 Intel 受审原生制品及对应构建收据。当前客户端选模能力只对 macOS arm64 的受审安装公开。 | 待制品与隔离证据。夹具保留缺项，定向入口在该目标明确报告缺少受审运行时。 |

受管驱动核验 `acp` 启动参数和构建收据，以隔离配置将 `@ai-sdk/openai-compatible` 指向私有回环 `/v1`。实际客户端端点为 `/v1/chat/completions`，只传会话中继令牌。原生技能与选集沿用既有策略，`cli_local` 使用主机自己的配置。

正向夹具使用合成授权的 API key 和 Chat 上游。它要求同一会话内完成两轮，回放 `read` 的助手调用 ID 和对应工具 ID，确认取消关闭上游流，并在撤权后拒绝续轮且零新增推理请求。ChatGPT 对照使用 GPT-6.1 Sol 和 Responses 上游。当前绑定连接准入按客户端原生协议选择端点，未授权 Chat→Responses 转换，夹具要求在选模阶段拒绝且上游零推理请求。此结论来自当前生产选模规则。共享准入改变时，复跑前须更新该对照的合同预期。

公共验收入口有一个静态确认的接线问题。`tests/support/acp_bound.rs` 将运行时和临时目录放在子进程当前目录内，`Gateway::start` 又将该目录作为聊天工作区。MiMo 会拒绝可执行文件或私有启动目录与工作区重叠。应由公共验收入口的负责人将聊天工作区设为隔离根内的独立子目录，并保持配置、运行时、临时目录在聊天工作区之外。

回归时分别用 `rustc -vV` 核对原生目标。Apple 芯片需将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向包含受审二进制与构建收据的专用目录。修好公共验收接线后运行以下命令，目标命中 1 项。记录实际主机、版本、摘要、源码版本、退出码和布尔回执。用原生回执确认工具回放的消息位置、撤权拒绝和辅助请求行为。真实账户及 `cli_local` 隔离对照需单独回归。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_mimo_code -- --ignored --exact --nocapture
```

[现有原生技能验收](../../skill-coexistence/mimo-code.md) · [验收夹具约定](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/README.md)
