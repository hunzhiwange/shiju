# Qwen Code macOS 绑定模型连接

2026-12-06 更新。macOS ARM 受管 Qwen 支持选中的官方 OpenAI Token Sharing 连接。订阅组复验使用 `openai/gpt-6.2-sol`。 [Qwen 订阅回执](../../ACP验收.md#qwen-code-回执openai-订阅)

| 原生目标 | 当前制品与门控 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 npm 包 `@qwen-code/qwen-code@0.26.7`，修订 `qwen-0.26.7-model-source-v2`。原生 Node 启动安装树的 `node_modules/.bin/qwen --acp`，入口及关联文件受摘要校验。 | 所选 API key 连接使用 Chat。官方 ChatGPT 订阅使用 Chat → Responses，保留工具调用 ID 和加密推理回放。 |
| `x86_64-apple-darwin` | 受管安装与 `session_model` 发布受平台门控。夹具暂存相同的 JS 制品来核对入口发现和摘要，拒绝路径无需启动 Qwen。 | API key 与 ChatGPT 均应在选模按平台拒绝，推理零请求。Intel 原生 Node 和隔离 `cli_local` 对照待取得。 |

受审补丁后的 `cli-entry.js` 合同 SHA-256 为 `89c392458627a27448ffaed32102554f0cb72a70f4ec1e60527fa56068afb387`。网关先检查受管制品和平台，再按选中模型的工具能力、端点协议和认证执行准入。Qwen 的客户端协议固定为 Chat。转换路径要求已绑定的官方 OpenAI Token Sharing 连接。

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装和发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [平台和客户端协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

驱动用私有配置固定 OpenAI Provider、会话模型别名和回环 `/v1`。受审补丁统一覆盖主模型与辅助内容生成器的认证和路由，`extra_body.model` 将请求绑定到所选模型。短期中继 bearer 经环境传给 Qwen，所选连接密钥由网关使用。驱动单测检查两份生成配置的一致性、回环端点和令牌的传递位置。

[Qwen 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen_tests.rs) · [受审补丁](../../../../../patches/acp-model-source/qwen/patch.json)

正式网关夹具使用合成 API key 和回环上游。Chat 分支用原生 `glob` 匹配隔离工作区的 `models.json`，核对工具结果、原调用 ID、第二轮、取消和撤权。Responses 型 API key 分支覆盖选模拒绝。Intel 夹具覆盖平台拒绝。订阅转换的定向测试覆盖工具续轮、撤权和非流式请求。历史 Darwin arm64 记录提供 `cli_local` 隔离和主、辅助 Chat 请求的对照。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/qwen.json) · [历史模型来源与辅助请求](../../../../shiju/acp-model-source/evidence/qwen.md) · [历史 v2 隔离验收](../../skill-coexistence/qwen.md)

## 统一回归

在两台原生目标机分别执行 `rustc -vV`。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据安装树，按夹具路径暂存 v2 npm 安装并保留相对 bin 链接。Apple 芯片的树中另放入原生 `bin/node`，用于隔离子进程的 PATH。记录实际制品版本与摘要。绑定入口在每种架构预期精确命中 1 项，每项包含两个独立场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_qwen -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib qwen_macos_managed_chat_uses_one_selected_model_and_private_relay
```

辅助请求用历史 Qwen 探针的 `--mode session-model --auxiliary` 路径复验，原生自有配置用 `--mode cli-local` 隔离对照。分别留存合同拒绝、运行条件缺失、回环成功与获授权的真实账户结果。原生回执只保存平台与版本、摘要、源码版本、命令和退出码、有效用例数、双方协议、脱敏认证布尔值及实际执行分支。
