# DeepAgents · macOS 绑定模型连接

2026-12-02 建立双架构静态基线。2026-12-07 在 Apple 芯片上通过 OpenAI 订阅实际编辑器验收。Intel 和原生 Chat API key 的回环仍待验证。

| 原生 Rust host | 制品与静态门控 | 回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受管 `deepagents-acp@0.1.42` v5，stdio ACP。同一安装合同核验 npm 锁定依赖和受审入口，`dist/cli.js` SHA-256 为 `55aace3a7b5eb077e8cb6314465f6fb965d8ee844d134e7f361bbca6f5396d4c`。 | 已选 API key 连接经 Chat 中继完成两轮、工具结果回放、取消和撤权。已绑定的官方 OpenAI Token Sharing 连接经 Chat → Responses 中继，支持流式输出和工具结果回放。 |
| `x86_64-apple-darwin` | 受管发现使用同一 v5 JS/npm 合同及入口摘要，运行依赖 Intel 原生 Node。当前 `session_model` 平台门控只覆盖 Apple 芯片。 | API key 和 ChatGPT 绑定均在选模阶段按平台拒绝，推理零请求。 |

[受管安装合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史 Apple 芯片 v5 记录](../../skill-coexistence/deepagents.md)

旧生产流入口曾统一拒绝已绑定连接。共享提交 `5fe52fb082` 将准入改为检查受审平台、模型能力、认证及协议。DeepAgents 驱动把 `--model openai:<id>` 和 `--workspace` 传给受审 CLI，入口显式关闭 Responses API。客户端只接收私有 HTTP 回环端点及会话中继令牌，生产授权仍由网关保管。当前可执行路由合同要求文本、流式和工具能力。Apple 芯片订阅复用网关的 Responses 流与加密推理回放。对非流式 Chat 请求，网关缓冲 Responses 流后返回 Chat JSON。

[选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议与平台分支](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [DeepAgents 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/deepagents.rs)

回环夹具接入真实网关与 ACP，只替换远端授权及推理服务。Apple 芯片正例经宿主文件读取获取隔离工作区的固定标记，校验同一工具调用 ID 在首轮结果及续轮历史中回放，并断言请求使用同一模型、Chat 端点及所选连接认证。取消轮使用保持打开的上游流，等待网关确认和断流。撤权后再次发送，要求拒绝且推理次数保持不变。历史 `cli_local` 证据使用独立原生配置，当前 v5 的本地来源隔离对照仍待验证。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/deepagents.json) · [历史本地来源对照](../../../evidence/acp-onboarding-deepagents.md)

[OpenAI 订阅验收回执](../../ACP验收.md#deepagents-回执openai-订阅)

## 统一回归

分别在 Apple 芯片和 Intel 原生主机用 `rustc -vV` 核对 host，并记录 OS、源码版本、`node --version` 和 `deepagents-acp --version`。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的暂存树，保留完整 v5 受管目录和相对 npm 入口链接，在暂存树 `bin/node` 放对应原生架构的 Node。两种架构各预期精确命中 1 项，运行两个隔离场景。记录命令退出码及脱敏的 `acp-bound-runtime`、`acp-bound-result`。历史记录仅用于定位旧准入路径和制品，当前红绿灯及真实账户分别留证。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_deepagents -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound::deepagents_macos::deepagents_fixture_preserves_native_binding_and_host_read_contract -- --exact
```
