# Claude Code macOS 模型连接静态记录

本轮静态核对了 macOS arm64 本机安装的 ACP 适配器入口摘要和 SDK 版本。未执行 Cargo 检查、编译、原生会话或账户验收，实际执行用例数为 0。退出码、请求协议和认证布尔值待定向回归采集。

| 原生目标 | 制品与生产门控 | 待采集回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 夹具固定 ACP 0.26.0、SDK 0.2.96、内嵌 Claude Code 2.1.96 对应的 npm 入口。静态读取当前安装的 `dist/index.js` 与审查记录中的 SHA-256 一致，为 `2859ccaa5ba91ed27b80614eae47399370015acbcbc7d01d1408c71f7964565d`。启动时仍须通过生产适配器和 SDK 摘要校验。 | 原生 Messages 绑定连接的两轮对话、工具结果 ID 回放和取消断流，以及 ChatGPT Responses 绑定连接的两轮对话和工具结果 ID 回放。两个场景均检查撤权后零新增请求。 |
| `x86_64-apple-darwin` | 夹具使用同版本 npm JavaScript 入口及入口摘要作为选模拒绝对照，须另行准备 Intel 原生 Node 和独立安装树。生产能力门控仅在 Apple 芯片发布 `session_model`，两个架构均公布 `cli_local`。 | 在 Intel 宿主核对版本和隔离，确认 Messages API key 和 ChatGPT 均在选模阶段被拒且推理请求为零。Intel 的受管启动和会话缺少原生回执。 |

Claude 的客户端协议为 Messages。旧选模准入只检查原生协议，导致 ChatGPT 的 GPT-6.1 Sol 绑定端点在候选模型阶段被拒。新的正向场景覆盖 Claude Messages 经网关转发至 ChatGPT Responses 的文本流和函数工具调用。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台与协议门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [历史模型来源回执](../../../../shiju/acp-model-source/evidence/claude.md)

固定 SDK 在关闭 thinking 后会附带默认温度 `1` 和必填 `max_tokens`。套餐中继校验请求上限，再由 Responses 端点决定采样和输出限制。非默认采样、显式 thinking、媒体和非流式请求继续按现有协议能力拒绝。 [网关转换](../../../../../crates/libs/model-transport/src/provider_transport.rs)

夹具通过正式网关和固定版本的 ACP 适配器执行两个场景。原生场景使用合成 API key，预期捕获四次已认证的 Messages 请求，其中一次用于检查取消。ChatGPT 场景使用回环 OAuth 和推理服务，预期捕获三次已认证的 Responses 请求，检查 `store=false`、流式响应和连续两轮回复。两个场景都用 `Read` 读取隔离工作区的 `models.json`，校对工具调用和工具结果的同一 ID，并确认下一轮保留该历史。ChatGPT 场景还检查工具结果包含文件内容。原生 Messages 的辅助模型、thinking 和 0.31.0 动态 effort 的历史依据见既有回执。 [绑定连接夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/claude.json) · [Claude 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/claude.rs) · [固定运行时身份](../../../../../crates/libs/acp-access-policy/src/access_policy/claude.rs)

## 统一回归

两种架构均先用 `rustc -vV` 核对实际原生宿主。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无账号资料的安装树。将固定版本的 npm 依赖放在该树的 `bin/node_modules`，以同在 `bin/` 内的相对符号链接 `bin/claude-agent-acp` 指向适配器的 `dist/index.js`，并将对应架构的 Node 可执行文件放在 `bin/node`。确认 Node、适配器、SDK 和内嵌 Claude Code 的版本及摘要后运行以下命令，预计每个架构分别命中 3 项驱动单测、1 项中继单测和 1 项原生用例。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_claude_
python3 scripts/cargo_slot.py cargo test -j 1 -p model-transport --features test-support --lib claude_chatgpt_relay_streams_tools_within_the_bound_responses_contract
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_claude -- --ignored --exact --nocapture
```

`cli_local` 使用既有独立验收脚本和隔离配置，对照 Claude 原生配置，不注入托管 SDK settings。Apple 芯片与 Intel 分别记录实际结果。真实账户仅在已获授权的私有环境单独验收。保留实际宿主、源码版本、制品摘要、退出码、用例数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。 [原生来源验收流程](../../../../shiju/acp-model-source/evidence/claude.md)
