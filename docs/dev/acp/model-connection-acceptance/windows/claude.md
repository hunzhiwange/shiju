# Claude Code · Windows 模型连接静态记录

| 原生 Rust host | 0.26.0 候选 | 0.31.0 原生 Messages 候选 | 受管制品 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | SDK 0.2.96，Code 2.1.96 的 `cli.js` | SDK 0.2.119，Code 2.1.119 的 x64 PE | `pending` |
| `aarch64-pc-windows-msvc` | SDK 0.2.96，Code 2.1.96 的 `cli.js` | SDK 0.2.119，Code 2.1.119 的 ARM64 PE | `pending` |

两版 ACP 入口均为 `dist/index.js`。固定 SHA-256 分别为 `2859ccaa5ba91ed27b80614eae47399370015acbcbc7d01d1408c71f7964565d` 和 `0aa4c4255951db9614d2867df5e905e23167bb581d1391da50995c6491262239`。0.31.0 的 PE 是 SDK 引擎。生产安装和发现仍缺受审原生 Node、多包入口与完整依赖锁。启动门槛拒绝 `npx` 回退。后续须复用 Windows DACL、重解析点及 Job 进程隔离，并接入私有 SDK 历史目录和 Windows 企业策略校验。现有驱动保留温度和工具能力校验、thinking 签名边界、辅助模型别名及企业配置冲突检查。 [前序制品与隔离记录](../../windows/claude.md) · [双架构制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json) · [Claude 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/claude.rs)

共享提交 `5fe52fb082` 将旧 `stream_inner` 对 ACP 绑定连接的统一拒绝改为按选模能力和原生协议准入。Claude 的客户端协议固定为 Messages。

| 独立场景 | 双架构静态预期 | 上游推理请求预期 |
| --- | --- | --- |
| 合成 API key，Messages → Messages | 网关建立并选中回环供应商连接后，会话选模按 `UnsupportedCli` 拒绝。此分支独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Messages → Responses | 当前 Windows 回归入口预期在建立连接阶段收到 `unsupported model connection method`。任务 6 的原生登录另行取证。即便登录成功，当前受管 Claude 平台门槛仍在，绑定协议校验只接受原生匹配端点。 | 0 |
| 独立 `cli_local` | 当前启动门槛要求受审 Windows 产物。补齐安装和隔离后，使用独立原生配置发起 Messages 请求。 | 待取证 |

绑定 Messages 协议匹配，实际正向请求待制品和隔离就绪。Messages → Responses 在当前绑定合同中缺少可用路由，实际协议拒绝须在保持账户与平台门槛的条件下补验。前序任务记录的 0.26.0 转换 Chat 与 `context_management` 的 422 对照、0.31.0 原生 Messages 的上下文及输出设置，也须在两种 Windows 架构上分别补验。 [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [绑定连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

## 统一回归

双架构夹具复用预登记的 `acp_bound_windows_claude`，其中两个拒绝场景均在启动前结束。当前公用解析器会先报 `missing reviewed runtime metadata`。任务 136 需允许无制品的连接和选模拒绝场景进入回归，同时继续要求会启动适配器的场景使用受审制品。新增两项独立 Windows 单测覆盖 Messages 分派及两种模型来源的启动门槛。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/claude.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [公用解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_claude_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_claude -- --ignored --exact --nocapture
```

共享接线完成后，每架构预计命中两项单测和一项端到端用例，后者含两个独立分支。待受审产物就绪后，从正式聊天入口补验 Messages 两轮回复、同一工具 ID 与结果回放、取消与撤权，以及错误来源或撤权后的零新增推理请求。按架构记录实际 OS、Rust host、源码版本、适配器版本和摘要、命令与退出码、命中数、请求协议、脱敏认证布尔值及执行分支。实测零推理请求时，协议和认证记为不适用。回环结果和获授权账户结果分别留证。

本轮只完成静态核对和用例编写。Cargo 检查、编译、单测、红绿灯、Windows 原生回环和真实账户验收均未执行，实际用例数为 0。
