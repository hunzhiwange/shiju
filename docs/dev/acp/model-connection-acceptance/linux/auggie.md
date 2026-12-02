# Auggie Linux 模型连接静态记录

本轮执行 0 项测试。红灯、绿灯、原生回环和获授权账户验收均待统一回归。表中的版本和摘要依据仓库固定合同。

| 原生 Rust host | 原生 ACP 对照 | 受管模型缺口 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@augmentcode/auggie@0.37.1` 原版 `augment.mjs`，通过 PATH 发现 `auggie --acp` | 待审 x86_64 Node 与 `node-pty` 完整布局或无 PTY 合同，以及 Linux 受限启动器 |
| `aarch64-unknown-linux-gnu` | 同一 npm 入口，使用原生 ARM64 Node | 待审 aarch64 Node 与 `node-pty` 完整布局或无 PTY 合同，以及 Linux 受限启动器 |

原版 JavaScript 入口的合同 SHA-256 为 `7d809fef34f9cb0eae57559ced737e225ec74a390cf325ea453871d847d716c9`。Linux 安装 profile 为 `Unavailable`，正式发现仍可使用操作者安装的原版入口。前序任务 8 的探针支持核对固定归档和原版入口，并单独暂存 v2 及 Linux MCP 候选。候选仍缺正式网关启动隔离及调用 ID 审批接线。现有受限启动依赖 Darwin 的 `sandbox-exec`。 [固定制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Linux 安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/auggie.rs) · [前序 Linux 记录](../../mcp-acceptance/linux/auggie.md)

旧聊天流统一拒绝绑定连接的 ACP。共享提交 `5fe52fb082` 将准入改为检查已审核的平台驱动和模型协议。当前 Linux Auggie 驱动槽位返回空，`session_model` 在选模阶段触发 `UnsupportedCli`。候选模型桥发送流式 `POST /v1/chat/completions`，使用会话中继令牌作为 Bearer 凭据。正式 Linux 私有工作目录的实际出站协议与认证均待取证。 [Linux 驱动槽位](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/linux/auggie.rs) · [共享准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [模型桥](../../../../../patches/acp-model-source/auggie/session-model.mjs)

- API key 对照使用 Chat → Chat，协议静态匹配。双架构夹具预期在正式网关选模阶段拒绝，推理请求数为零。受审入口与隔离到位后，补验正式聊天入口的两轮回复、同一工具调用 ID 和结果回放、取消上游流及错误来源或撤权后零新增请求。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/auggie.json)
- ChatGPT GPT-6.1 Sol 的上游为 Responses。双架构夹具使用回环授权，预期先触发同一平台门控并保持零推理请求。平台解阻后，现有原生协议准入预期另在协议校验阶段拒绝 Chat → Responses。该协议拒绝须单独取证。 [共享准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [macOS 协议对照](../macos/auggie.md)
- `cli_local` 使用 Auggie 原生配置。使用获授权的独立用户目录另行检查登录和模型请求。该对照的两轮、工具回放和取消均待原生验收。 [前序 Linux 记录](../../mcp-acceptance/linux/auggie.md)

## 统一回归

在两种原生 GNU 主机分别执行 `rustc -vV`，记录 OS、Rust host、源码版本、原生 Node 和 Auggie 版本及实测入口摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的专用安装树，把固定归档中原版 `augment.mjs` 作为可执行的 `bin/auggie` 放入该树；如需符号链接，将原版包与相对链接都放在 `bin` 内。集成入口每架构预期命中 1 项，其中包含两个独立的选模拒绝分支。全链路正向场景继续依赖前序任务的制品与隔离。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_auggie_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_auggie -- --ignored --exact --nocapture
```

记录退出码、实际命中数、已执行分支与推理请求数。发生推理请求时记录协议和脱敏认证布尔值，零请求拒绝的推理协议和认证填不适用。回环和真实账户分别留证。
