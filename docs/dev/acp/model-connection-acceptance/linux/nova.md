# Nova Linux 模型连接静态记录

本轮实际运行 0 项。Cargo 检查、编译、红绿灯、回环、两种原生 GNU 主机及获授权账户验收均待回归。以下版本和摘要来自仓库中的固定制品合同。

| 原生 Rust host | 正式 `cli_local` 来源 | `session_model` 缺口 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | npm `@compass-ai/nova@1.1.65`，原生 Linux GNU x86_64 Node，PATH 发现 `nova acp`。 | 任务 33 的 v5 候选尚缺受审网关入口、与会话绑定的 ACP 和 MCP 隔离，以及正向模型连接回执。 |
| `aarch64-unknown-linux-gnu` | 同一 npm 包，原生 Linux GNU aarch64 Node，PATH 发现 `nova acp`。 | 同一 v5 候选须独立核对 ARM64 安装、隔离和正向模型连接。 |

固定包内原版 `scripts/bin-wrapper.mjs` 的合同 SHA-256 为 `82f4ea07714bc0227d9c7206420acc1fdb41cd2f4a2886d1146db47af456119b`。任务 33 探针还核对 `dist/cli.js` 的原版摘要、安装身份和正式发现参数。v5 候选使用独立的 Linux 覆盖摘要和 HTTP MCP 投影，仍须由正式网关完成会话隔离与审批绑定。 [固定制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [候选覆盖清单](../../../../../patches/acp-model-source/nova/linux.json) · [任务 33 验收入口](../../mcp-acceptance/linux/nova.md)

旧聊天入口统一拦截已绑定的 ACP 连接。共享提交 `5fe52fb082` 改为按驱动能力和协议处理。当前 Nova Linux 配置为 `Local`，Linux 驱动表没有 Nova，选模在查询绑定模型和构造私有中继前返回 `UnsupportedCli`。前序 Linux 探针已同步当前网关的 HTTP 400 错误断言。 [Linux 配置](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/nova.rs) · [能力门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [前序探针](../../../../../scripts/acp_skill_coexistence/nova_linux_acceptance.py)

- API key 使用 Messages → Messages，协议静态匹配。两架构夹具预期在选模阶段拒绝，推理请求数为零。正式受审入口交付后，从聊天入口补验两轮、工具调用与结果 ID 回放、取消及撤权后的零新增请求。 [Nova 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/nova.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/nova.json)
- ChatGPT GPT-6.1 Sol 的上游为 Responses，Nova 固定使用 Messages。当前夹具预期先命中平台门控。平台解阻后，现有绑定准入要求原生协议，Messages → Responses 在此组合的合同下预期于协议校验拒绝并保持零上游请求。两种拒绝均需对应阶段的原生回执。 [共享协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- v5 延续受管模型配置的思考能力限制。签名与思考块沿现有 Messages 边界处理。普通子代理是否沿用同一私有中继，以及取消与撤权传播情况，均待原生取证。`cli_local` 对照使用独立用户目录、获授权的 Nova 同意记录及其自有模型配置，按前序流程复核。 [受管模型描述](../../../../../patches/acp-model-source/nova/session-model.mjs) · [Linux 前序验收](../../mcp-acceptance/linux/nova.md)

## 2026-12-03 接续静态复核

任务 33 的编号卡片已清理，但当前正式实现仍是 `Profile::Local`，`linux_driver("nova")` 仍无注册。Linux v5 覆盖清单和候选探针已交付，不能再把候选代码缺失作为阻塞；未交付的是将该候选接入正式网关的受审入口，以及绑定真实会话、当前权限和审批的 ACP/MCP 隔离。候选探针直接启动补丁入口并使用 HTTP MCP 夹具，不能替代该宿主实现。此为 `session_model` 正向链路的实施依赖，不是仅待补采原生回执。

本卡新增来源选择边界和未审入口拒绝后的无残留测试：`session_model` 保持 `UnsupportedCli`，`cli_local` 仍可选择；直接调用 Nova 配置器遇未受审入口时，命令、参数、环境和模型 ID 不被改写，私有配置目录仍为空。协议用例同时覆盖本协议 Messages 和 ChatGPT Responses 的选模元数据，CLI wire 均保持 Messages。未改共有驱动、能力发布或前序安装逻辑。[Linux 专属单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/nova_linux_tests.rs)

可独立推进的分支：

- 本卡的双架构 API key / ChatGPT 选模拒绝夹具及上述单测已写齐，待统一回归；它们不依赖 v5 正向宿主接入。
- 原版 `cli_local` 的安装、发现及原生模型对照仍可按前序探针补验，需要对应 GNU 主机、原生 Node、固定 npm 包与经授权的同意记录和自有模型配置。缺这些验证条件不阻断拒绝分支的实施。
- v5 候选回环可按前序候选命令独立补验，需要固定归档和获授权同意记录；结果只证明候选范围。
- 正向 `session_model` 仍需前序/共享所有者交付 Linux 受审安装与发现、实际入口摘要及参数、会话私有 ACP/MCP 隔离和审批绑定，再由本卡消费该入口补写正向夹具。共有接线按公共计划由任务 136 收口，不能由本卡直接启用 Darwin 配置器或放开平台门控。

本轮只读核对源码和补写单元测试，未运行 Cargo、测试、候选探针、实机或账户请求。下面命令仅为统一回归入口，不是通过记录。

## 统一回归

在两种 GNU Linux 原生主机分别执行 `rustc -vV`，记录 Node 和 Nova 版本及实际制品摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的专用安装树。按夹具的 `entry` 摆放原版 npm 包，从该树的 `bin/nova` 以树内相对符号链接指向原版入口，所需原生 Node 放在 `bin/node`。集成入口每架构预期命中 1 项，包含 API key 和回环 ChatGPT 连接的选模拒绝。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_nova_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_nova -- --ignored --exact --nocapture
```

第一条预计命中 4 项普通单测，另有 1 项需归档及授权同意记录的候选实机用例默认忽略；以实际测试数为准。第二条每架构预计命中 1 项集成用例，仍验证选模拒绝，不能记为正向模型连接通过。

回执分别记录源码版本、原生 host、制品版本与实测摘要、退出码、命中数和实际分支。上游收到请求时记录协议和脱敏认证布尔值，零请求拒绝的协议和认证填不适用。真实账户仅在获授权环境单独取证。
