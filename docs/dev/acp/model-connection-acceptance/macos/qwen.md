# Qwen Code macOS 绑定模型连接

2026-12-02 静态记录。任务 50 补齐双架构夹具和驱动单测。Cargo 检查、编译、单测、红绿灯及双架构原生验收均未执行，实际命中 0 项。OS、Rust host、Node 与 CLI 的实测版本、退出码、推理请求数和认证布尔值待采集。

| 原生目标 | 当前制品与门控 | 待验场景 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 npm 包 `@qwen-code/qwen-code@0.26.7`，修订 `qwen-0.26.7-model-source-v2`。原生 Node 启动安装树的 `node_modules/.bin/qwen --acp`，入口及关联文件受摘要校验。 | 所选 API key 连接使用 Chat。两轮完成、同一工具调用 ID 回放、取消和撤权均待验。ChatGPT 的 Responses 绑定应在选模拒绝，推理零请求。 |
| `x86_64-apple-darwin` | 受管安装与 `session_model` 发布受平台门控。夹具暂存相同的 JS 制品来核对入口发现和摘要，拒绝路径无需启动 Qwen。 | API key 与 ChatGPT 均应在选模按平台拒绝，推理零请求。Intel 原生 Node 和隔离 `cli_local` 对照待取得。 |

受审补丁后的 `cli-entry.js` 合同 SHA-256 为 `89c392458627a27448ffaed32102554f0cb72a70f4ec1e60527fa56068afb387`。本轮静态比对了本地暂存包的六个文件摘要和入口链接。当前网关先检查受管制品和平台，再按选中模型的工具能力、端点协议和认证执行准入。共享修复 `5fe52fb082` 已移除旧流入口对 ACP 绑定连接的统一拒绝。Qwen 的客户端协议固定为 Chat，当前绑定准入要求原生协议路由，Responses 型 ChatGPT 连接没有该路由。生产门控沿用现有实现。

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装和发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [平台和客户端协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

驱动用私有配置固定 OpenAI Provider、会话模型别名和回环 `/v1`。受审补丁统一覆盖主模型与辅助内容生成器的认证和路由，`extra_body.model` 将请求绑定到所选模型。短期中继 bearer 经环境传给 Qwen，所选连接密钥由网关使用。驱动单测检查两份生成配置的一致性、回环端点和令牌的传递位置。

[Qwen 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs) · [驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qwen_tests.rs) · [受审补丁](../../../../../patches/acp-model-source/qwen/patch.json)

正式网关夹具用合成 API key 和回环上游。首轮通过原生 `glob` 匹配隔离工作区的 `models.json`，工具续请求和第二轮均校验成功结果及原工具调用 ID。取消轮等待请求抵达上游，再要求网关确认取消并关闭流。撤权后的请求应被拒绝，推理计数应保持不变。同一夹具在两个架构分别检查上表中的拒绝分支。历史 Darwin arm64 记录提供 `cli_local` 隔离和主、辅助 Chat 请求的对照，本次绑定回归仍需独立留证。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/qwen.json) · [历史模型来源与辅助请求](../../../../shiju/acp-model-source/evidence/qwen.md) · [历史 v2 隔离验收](../../skill-coexistence/qwen.md)

## 统一回归

在两台原生目标机分别执行 `rustc -vV`。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据安装树，按夹具路径暂存 v2 npm 安装并保留相对 bin 链接。Apple 芯片的树中另放入原生 `bin/node`，用于隔离子进程的 PATH。记录实际制品版本与摘要。绑定入口在每种架构预期精确命中 1 项，每项包含两个独立场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_qwen -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib qwen_macos_managed_chat_uses_one_selected_model_and_private_relay
```

辅助请求用历史 Qwen 探针的 `--mode session-model --auxiliary` 路径复验，原生自有配置用 `--mode cli-local` 隔离对照。分别留存合同拒绝、运行条件缺失、回环成功与获授权的真实账户结果。原生回执只保存平台与版本、摘要、源码版本、命令和退出码、有效用例数、双方协议、脱敏认证布尔值及实际执行分支。
