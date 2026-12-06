# iFlow macOS 绑定模型连接

2026-12-02 静态记录。本轮接入双架构夹具并编写驱动单测。夹具 JSON 与文档相对链接已核对，本地缓存的 v2 入口和引擎摘要均与合同一致。Cargo 检查、编译、测试、红绿灯和原生验收均待统一回归，实际测试数为 0。本轮的 OS、Rust host、Node 和 CLI 版本、运行退出码、推理计数及认证布尔值待采集。

| 原生目标 | 制品与准入 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `@iflow-ai/iflow-cli@0.5.19`，修订 `iflow-0.5.19-model-source-v2`。安装器与能力发布均要求对应的受审安装。 | 所选 API key 连接经 Chat 中继完成两轮、同工具 ID 续传、取消及撤权。官方 OpenAI token sharing 经 Chat → Responses 中继。未获准的 Responses 路由在选模阶段拒绝。 |
| `x86_64-apple-darwin` | 静态拒绝夹具使用同一个 npm JavaScript 入口校验制品发现。当前受管安装器和 `session_model` 发布条件排除 Intel。该夹具无需启动 iFlow。 | API key 与 ChatGPT 均在选模阶段按平台拒绝，推理零请求。独立 `cli_local` 对照需原生 Node、iFlow 安装和获授权后的隔离配置。 |

受审入口 `bundle/entry.js` 的 SHA-256 为 `55710b7cfea2e5aefebfe0acec4eaf3e647d34538ee5835a3d724a49853d1fa6`，引擎 `bundle/iflow.js` 为 `e8590e0e5923809928c2c831272fe4d05f917a13e95dfd862fb1c52c4634cd57`。正式启动路径使用 `node_modules/.bin/iflow`；注册参数为 `--experimental-acp`，驱动追加 `--shiju-model-source`。原生 Chat 路由要求模型具备 temperature 能力。官方订阅由中继处理 iFlow 的采样默认值和输出限制，保持订阅模型配置。驱动只使用带显式端口的 HTTP 数字回环，将短期会话 bearer 配置到私有 `IFLOW_HOME`，并为 `IFLOW_baseUrl` 追加 `/v1`。上游推理来自 `/v1/chat/completions`。

[受管制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [发现和安装门控](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [平台和协议门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/iflow.rs)

旧流入口曾统一拒绝已绑定供应商连接。共享修复 `5fe52fb082` 改为按平台、工具能力及带认证的原生协议路由准入。iFlow 请求 Chat。Darwin arm64 的受管入口允许已绑定的官方 OpenAI token sharing 路由，并执行中继的流和工具历史转换。其余绑定保持原生 Chat 准入。 [订阅验收回执](../../ACP验收.md#iflow-回执openai-订阅)

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [历史来源回执](../../../../shiju/acp-model-source/evidence/iflow.md) · [历史 Darwin arm64 v2 回执](../../skill-coexistence/iflow.md)

回归入口走正式网关与 ACP，回环替换远端授权和推理。推理端发起只读原生 `glob` 查找隔离目录里的合成 `models.json`。工具后的续请求和同会话第二轮均要求上游收到同一个调用 ID、工具名和文件名结果。取消轮要求网关确认并关闭上游流。撤权后重试须被拒绝且推理计数不增加。历史回执中的模型来源回环与本次绑定回环分别留档，真实账户回执需在获授权环境采集。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/iflow.json)

2026-12-06 Darwin arm64 复验通过真实订阅编辑器请求，验证 59 次成功推理、工具写入与同请求续传。隔离未获准 Responses 对照在选模阶段拒绝且零推理请求。原生 API key 回环在聊天阶段报告端点或模型不匹配，Intel 对照待回归。

## 统一回归

在两个原生架构分别用 `rustc -vV` 记录实际 host。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用的无凭据暂存树，依夹具路径放入受审 v2 npm 安装，保留包内文件和相对 bin 链接。Apple 芯片另将原生 Node 放在暂存树的 `bin/node`，供隔离进程按 PATH 查找。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_iflow -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib iflow_macos_
```

红灯和绿灯使用相同的绑定入口，在相应源码版本分别运行。每个原生架构预期精确命中 1 项绑定用例，内含两个隔离场景。驱动过滤预期 Apple 芯片命中 2 项，Intel 命中 3 项。保存实际版本与摘要、退出码、命中数和脱敏后的 `acp-bound-runtime`、`acp-bound-result`。分别记录合同拒绝、运行条件缺失、绑定回环和真实账户回执。
