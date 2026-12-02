# Poolside macOS 绑定模型连接

2026-12-02 按共享准入和验收入口 `5fe52fb082`、`bd6c7fe149`、`e7e550e8f9` 静态核对。本轮未执行红灯、绿灯、Cargo、单元测试或本机验收，实际命中 0 项。当前回环和真实账户均无退出码、协议或认证回执。

| 原生 Rust host | 制品与门控 | 当前记录 |
| --- | --- | --- |
| `aarch64-apple-darwin` | Poolside 1.0.16 v3，受审入口 `config/acp-runtime/poolside-1.0.16-model-source-v3/pool`。启动器 SHA-256 为 `7aacfe58ead97965dc8ccff880c22c59c16a0327ba2a973b3712bc9ba90516e6`，`pool-native` 为 `5dcb0162fd21a535e4f67117125e7d205e27a6881862aa223d0424082848f874`。安装合约同时固定 HTTP MCP 桥和 stdio 模块。 | 受审安装可公开 `session_model`，此时源能力隐藏 `cli_local`。绑定连接的回环验收待执行。 |
| `x86_64-apple-darwin` | 现有安装合约只有 Darwin ARM64 归档，受管客户端选模按目标和受审安装门控。 | 夹具缺 Intel 受审制品和隔离回执。独立单测固定 `session_model` 受限及 `cli_local` 来源可选的预期，原生配置和模型执行待验。 |

旧版 `stream_inner` 对绑定连接和 ACP 组合统一报错，提示改用官方客户端的本地模型来源。现有共享准入按受审安装、客户端协议以及端点、模型和认证合同判定。Poolside 驱动核对 `acp` 参数、安装摘要、私有回环地址和工具能力，启动器以会话中继令牌配置 Poolside。受审入口通过本机 Docker 启动受限工具环境。既有 Darwin ARM64 v3 共存验收确认实际使用 Chat Completions 和可按 ID 关联的 `read` 结果，仅作为本轮夹具的设计依据。 [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/poolside.rs) · [安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [既有共存验收](../../skill-coexistence/poolside.md)

- API key 对照预期通过流式 `POST /v1/chat/completions` 收到同一会话的两个完整回复。第二轮请求只读工作区文件，续请求校验助手调用和工具结果消息的同一 ID。第三轮停流后检查上游流关闭，撤权后再请求须被拒绝且零新增推理。首跑需确认原生消息位置、相对读取路径、结果内容和撤权错误。
- ChatGPT 对照用合成 `gpt-6.1-sol`。Poolside 的 Chat 源与该连接的 Responses 上游不同，当前绑定准入只接受匹配的原生协议端点。预期选模以协议不支持拒绝且零推理请求。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/poolside.json)

## 统一回归

分别用 `rustc -vV` 核对两种原生主机。在 ARM64 私有环境准备完整 v3 制品树，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该无凭据目录。运行受审入口的 `--version` 并核对四个文件摘要。测试进程使用私有 HOME，启动器需要该 HOME 内的 `.docker/run/docker.sock` 或本机标准 `/var/run/docker.sock`。共用运行器只暂存制品目录，后续回归须提供专用 Docker 环境的标准 socket，或者由共用验收入口按既有 Poolside 共存探针将专用 socket 接入私有 HOME。测试结束后以专用环境中的工作区范围核对容器回收。 [共用验收入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [既有专用 Docker 接线](../../../../../scripts/acp_skill_coexistence/poolside.py)

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_poolside -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_poolside_
```

绑定连接入口须命中 1 项。协议单测在 ARM64 应命中 1 项，Intel 应命中 2 项，其中一项专门校验门控。记录实际源码版本、运行宿主、制品摘要、退出码、命中数和脱敏的 `acp-bound-result`、`acp-bound-runtime`。真实账户和可用目标上的 `cli_local` 私有配置对照需要独立回执。
