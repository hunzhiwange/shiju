# Pi macOS 绑定模型连接

2026-12-02 静态记录。本轮编写双架构夹具和驱动单测。Cargo 检查、编译、单测、红绿灯、原生运行和真实账户验收均待统一回归，实际执行测试数为 0。OS、Rust host、实际 Node 和 Pi 版本及摘要、命令退出码、推理请求数和认证布尔值待采集。

| 原生目标 | 制品与准入 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 注册 key `pi`。受管修订 `pi-0.0.22-model-source-v5` 固定适配器 `pi-acp@0.0.22` 和引擎 `@mariozechner/pi-coding-agent@0.73.1`。正式入口为 `node_modules/.bin/pi-acp`，参数为空。 | 有效 API key 绑定以 Chat 完成两轮、工具结果回放、取消与撤权。Responses 型 ChatGPT 组合在选模阶段按协议拒绝，推理零请求。 |
| `x86_64-apple-darwin` | 当前发布条件和受管安装器将 Pi 的 `session_model` 限于 Apple 芯片。测试暂存同一组 JavaScript 文件供正式发现和摘要检查，预期两种连接都在选模结束，无需启动适配器。 | API key 与 ChatGPT 均在选模阶段按平台拒绝，推理零请求。`cli_local` 对照仍需 Intel 原生 Node、独立安装和隔离配置。 |

适配器 `dist/index.js` 的合同 SHA-256 为 `5603e74196bf99c4a5eb1fcc171a14d3d4a90dabaf6554103bed499969322036`。引擎 `dist/cli.js` 的合同 SHA-256 为 `e959f463b06ddd15ed882783ac02f39ecaeef950ef967da86380f39dda6595fa`。Pi 的版本通过包元数据和引擎版本回显核对，适配器版本以包元数据及 ACP 初始化回显为准。

[受管制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [发现和安装](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [平台能力及驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

旧聊天入口曾统一拒绝已绑定连接。共享修复 `5fe52fb082` 按正式驱动、平台、模型工具能力和已认证的原生协议路由准入。Pi 使用私有 `session-provider` 的 `openai-completions` 配置并请求 `/v1/chat/completions`，子进程只接收会话中继令牌。ACP 提示前通过 `session/set_model` 应用选定别名。Pi 的 Chat 请求没有当前绑定 ChatGPT 连接所需的原生 Responses 路由。现有准入和启动逻辑覆盖静态核对范围，生产能力门槛维持原状。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [私有 Provider 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs)

夹具走正式网关选模及聊天入口，回环替换远端授权与推理。合成模型调用 Pi 原生 `read` 读取隔离目录内的空型录 `models.json`。工具完成后的请求和第二轮均断言相同的工具 ID、工具名和读取结果。取消轮断言挂起的上游流关闭，撤权后的重试须被拒绝且推理计数保持不变。

历史 Darwin arm64 回执已记录旧模型来源路径的回环、同工具 ID 回放和隔离 `cli_local`。本次 v5 绑定网关回环和真实账户均待采集。真实账户及独立 `cli_local` 对照使用各自获授权的隔离配置。Responses 型 ChatGPT 的合同不适用与缺制品、缺账户或缺主机的运行条件分别记录。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/pi.json) · [历史模型来源回执](../../../../shiju/acp-model-source/evidence/pi.md) · [历史原生工具回执](../../mcp-policy-audit/coexistence/pi.md)

## 统一回归

两种原生架构分别用 `rustc -vV` 记录实际 host。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用的无凭据暂存树，按夹具路径放入 v5 安装，保留相对 npm bin 链接、包结构和配套引擎。Apple 芯片另需将对应架构的 Node 可执行文件放在暂存树的 `bin/node`，以便隔离进程按 PATH 启动。红灯和绿灯在对应源码版本上使用同一绑定命令。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_pi -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib pi_macos_
```

绑定命令在每种架构预期精确命中 1 项，含两个隔离连接场景。驱动单测预期 Apple 芯片命中 1 项、Intel 命中 2 项。记录源码修订、实际制品摘要、命令退出码、有效测试数及脱敏的 `acp-bound-runtime`、`acp-bound-result`。原生受限桌面启动与真实账户分别取证。
