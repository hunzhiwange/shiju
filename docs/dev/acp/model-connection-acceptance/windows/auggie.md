# Auggie · Windows 模型连接静态记录

| 原生 Rust host | 前序任务 29 固定的候选 | 正式安装合同 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `@augmentcode/auggie@0.37.1`，可选 `node-pty@1.2.0-beta.14` 的 `win32-x64` | `pending` |
| `aarch64-pc-windows-msvc` | 相同 npm 版本，可选 PTY 的 `win32-arm64` | `pending` |

两种架构的候选共用 `augment.mjs`，原始入口的 SHA-256 为 `7d809fef34f9cb0eae57559ced737e225ec74a390cf325ea453871d847d716c9`，要求 Node.js ≥20。正式安装还需要适用的供应商授权、各架构受审的原生 Node 与补丁包树，以及 Windows 私有启动租约和进程隔离。现有历史目录使用当前用户专用 DACL，并复用重解析点校验。生产选模关闭 `session_model` 和 `cli_local`。启动校验在写入模型或认证配置前拒绝缺少受审制品的启动。 [双架构合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/auggie.json) · [前序制品与隔离记录](../../windows/auggie.md) · [Auggie 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/auggie.rs)

旧 `stream_inner` 对绑定连接的 ACP 请求统一拒绝。共享提交 `5fe52fb082` 改为按平台来源与绑定模型的原生协议准入。Auggie 分派为 Chat，已审平台的 `--acp` 启动通过私有配置将模型、回环地址和会话中继令牌交给模型桥。模型桥发送 `POST /v1/chat/completions`，供应商认证由网关持有。Windows 私有目录的实际出站行为待原生验证。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [模型桥](../../../../../patches/acp-model-source/auggie/session-model.mjs)

| 独立场景 | 两架构静态预期 | 预期上游推理请求 |
| --- | --- | --- |
| 合成 API key，Chat → Chat | 建立并选中回环供应商连接后，会话选模以 `UnsupportedCli` 拒绝。此分支独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 网关在建立连接时返回 `unsupported model connection method`。任务 6 提供获授权的本机登录后，仍需通过 Windows 模型来源门槛。当前绑定合同要求原生协议匹配，Chat → Responses 的实际拒绝阶段待复验。 | 0 |
| `cli_local` | 待受审制品和隔离接入后，使用获授权的独立 Auggie 原生配置验收。 | 待取证 |

## 统一回归

独立夹具已接入预登记的 `acp_bound_windows_auggie`。两种拒绝预期均发生在启动前，所以夹具省略运行时元数据。共享提交 `20f8c0ed88` 已接通无制品的连接与选模拒绝场景：`parse_card` 调用 `validate_prelaunch_rejections`，仅允许连接或选模阶段拒绝省略制品。启动及正向场景仍必须使用受审制品，旧 `missing reviewed runtime metadata` 阻塞已消除。Windows 单测新增 Chat 协议分派与双模型来源门控，复用现有三项历史目录测试。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/auggie.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [公用解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [ChatGPT 登录门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_auggie_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_auggie -- --ignored --exact --nocapture
```

当前每种原生架构的端到端命令预期命中 1 项，包含两个独立拒绝场景。待制品与隔离具备后，从正式聊天入口补验 Chat → Chat，核对两轮回复、同一工具 ID 与结果回放、取消断流，以及错来源和撤权后上游零新增请求。真实账户在获授权环境中单独取证。按架构记录 OS、Rust host、源码版本、Node 与 CLI 版本、制品摘要、命令退出码、命中数、请求协议、脱敏认证布尔值和实际分支。确认零推理请求后，实际推理协议与认证布尔值记为不适用。

本轮仅完成静态核对及用例编写。Cargo、单测、红绿灯、Windows 原生回环及真实账户验收均未执行，实际测试数为 0。两个架构均待采集实测回执。

## 2026-12-03 实施边界复核

双架构安装合同仍为 `pending`；当前未提供受审 Node 与补丁包树，Windows 私有启动租约仍只允许 GLM，Auggie Windows 进程隔离尚未接线。因此 Chat 正向分支仍缺实施所需前序产物，并非仅缺回归。已有两项协议/来源门控用例、三项历史目录用例和双架构启动前拒绝夹具完整保留，未重复新增测试。拒绝分支可独立统一回归；任务 6 的测试专用 Windows 登录入口不改变非 Unix 端到端夹具的正式连接拒绝路径。Linux 分支的并行改动未作为 Windows 制品或隔离证据。

下一步由前序任务 29/共享任务 53 交付有适用授权的双架构运行时、安装发现与私有隔离接线，再推进原生 Chat 正向闭环。此次未运行 Cargo、单测或实机验收，实际测试数仍为 0。
