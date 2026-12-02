# Amp ACP macOS 模型连接静态记录

2026-12-02 核对了仓库中的驱动、制品合约和正式网关回归入口。本轮未执行 Cargo、单元测试或实机验收，实际测试数为 0。两种架构的实际主机、退出码、认证布尔值及真实账户回执均待补。

| 原生目标 | 当前制品和门控 | 待验项目 |
| --- | --- | --- |
| `aarch64-apple-darwin` | `amp-acp@0.12.0` 与 `@sourcegraph/amp@0.0.1778732631-gc5875c`，受管修订 `amp-acp-0.12.0-model-source-v5`。ACP stdio 入口为 `node_modules/.bin/amp-acp`，空参数，解析到 `amp-acp/dist/index.js`，预期 SHA-256 为 `d56eae64eb5cf820fd6ea982e8298cedca182a1b52fe104965ee89fa19ed40c9`。注册表继续核验控制桥、Worker 启动器及 Worker 本体。 | Messages API key 两轮回环、ChatGPT 拒绝、取消与撤权、获授权真实账户。仓库已有不同验收任务的 arm64 协议回执。 |
| `x86_64-apple-darwin` | 固定 npm 双包的受管安装在 Intel 受生产平台门控。缺受审 Intel 运行时、Node 及本地 Worker 隔离回执。 | 执行来源门控单测。端到端入口留待 Intel 制品与生产接线可用后补验，夹具只登记 arm64。 |

[安装入口与平台门控](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [既有 arm64 技能验收](../../skill-coexistence/amp-acp.md#受管-v5-复验)

旧 `stream_inner` 曾统一拒绝 ACP 绑定连接。共享修复 `5fe52fb082` 改为按已审平台和模型协议准入。Amp 驱动固定使用 Anthropic Messages，要求工具能力、空参数和私有回环端点。Worker 将指定模型请求送至 `/v1/messages`，子进程使用会话中继令牌，网关向上游附加所选连接的 `x-api-key`。当前选模只接受符合原生协议的绑定，GPT-6.1 Sol 的 ChatGPT 连接只提供 Responses，夹具预期在选模时拒绝且上游推理请求为零。两种架构均关闭 `cli_local`，该分支按当前合同不适用。

[Amp 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs) · [协议与来源门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Worker 控制桥](../../../../../patches/acp-model-source/amp-acp/local.mjs)

夹具使用生产网关选模与 `/chat/stream`，预期完成两轮回复，首轮经宿主 `Read` 读取工作区中的合成 `models.json`，校验同一 `tool_use.id`、`tool_result.tool_use_id` 和读取内容进入续轮，之后取消流式第三轮并验证撤权后零新增推理。共享回归入口需为当前会话的只读探针接上单次审批，限定 `Read` 和夹具路径。若固定 Worker 发出非流式 `set_title` 请求，共用回归入口需同样核对所选模型和鉴权，再返回独立的 Messages JSON 响应。当前共用入口只接受流式响应。消息位置、读取结果的内容形态与辅助请求顺序均待原生首跑确认。

[Amp 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/amp-acp.json) · [共享验收入口](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [既有只读审批探针](../../../../../scripts/verify_acp_skill_coexistence.py)

两种架构各先用 `rustc -vV` 核对 Rust host，定向单测预期各命中 3 项。Apple 芯片准备无凭据的 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，包含完整受管 v5 安装树和适合当前架构的 Node。补齐共用审批接线后，端到端入口预期命中 1 项。记录 OS、源码版本、Node 和适配器版本与摘要、实际退出码和有效断言数、上下游协议、布尔鉴权结果及执行分支。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_amp_acp_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_amp_acp -- --ignored --exact --nocapture
```
