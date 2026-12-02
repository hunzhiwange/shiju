# Corust Agent Windows 模型连接静态记录

| 原生 Rust host | v0.6.0 制品合同 | 当前启动门禁 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 固定资产 `419147801`，入口 `config/acp-runtime/windows/corust-agent-0.6.0-x86_64/corust-agent-acp.exe`，ACP 参数为空。EXE SHA-256 为 `64888116d03e68a695726cff675facf47e26f9f4c6b94de7e3ef71f6a8524681`。 | 允许安装与发现。`session_model` 和 `cli_local` 均关闭，缺少请求私有工作区、配置投影及受审 OneRouter 转发。 |
| `aarch64-pc-windows-msvc` | 固定发行缺原生 ARM64 制品，合同状态为 `pending`。 | 安装和两种模型来源均关闭。 |

版本、入口和摘要来自已有安装合同及前序制品记录。Windows 原版 `initialize` 的 LPAC 探针已编写，结果待验。 [安装合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/corust-agent.json) · [Windows 深度接入和隔离缺口](../../windows/corust-agent.md)

- 提交 `5fe52fb082` 将旧聊天流对 ACP 绑定连接的统一拦截改为受审驱动及协议准入。正式 Corust 分派为 Chat，已审驱动以 `workspace_models` 绑定模型，OneRouter 使用 `/v1/onerouter/chat/completions`，中继对应上游 `/v1/chat/completions`。Windows 驱动在写私有配置前拒绝启动。新增定向单元用例同时锁定 Chat 分派及两种模型来源的 `UnsupportedCli` 门禁。 [正式协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs) · [Windows 用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/corust_windows_tests.rs)
- 原生供应商分支独立保存并选择合成 API key。Chat → Chat 符合客户端协议，双架构夹具预期 `session_model` 在选模时返回 `UnsupportedCli`，上游推理请求为零。待前序任务补齐固定制品及隔离后，从正式聊天入口验证两轮、同一工具调用 ID 和结果回放、取消、撤权、零新增推理，以及用 Corust 自有配置的 `cli_local` 对照。图谱复用已审只读范围和现有审批。 [选模准入](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/corust-agent.json)
- ChatGPT GPT-6.1 Sol 使用 Responses。当前 Windows 夹具预期在连接授权阶段返回 `unsupported model connection method`，上游推理请求为零。任务 6 补齐本机登录证据后，仍需核对平台门禁与绑定连接的原生协议合同。当前合同要求协议匹配，Corust 的 Chat 无对应 ChatGPT Responses 绑定路由。真实账户验收另行留证。 [本机授权门禁](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [绑定连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- 任务 8 已登记 `acp_bound_windows_corust_agent`。当前加载器先解析整个文件，ARM64 的无制品条目预计触发 `missing reviewed runtime metadata`，两架构都会在进入网关前停止。任务 8 或 136 需接通无制品主机的拒绝分支，分别约束选模拒绝和 Windows ChatGPT 连接拒绝。x64 暂存还需复用私有 Windows 目录助手创建 DACL 后再复制制品并复验正式发现。 [共有夹具入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 制品发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [私有目录助手](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

## 待统一回归

在两个原生架构核对 `rustc -vV`。公共接线补齐后，x64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的固定版正式安装树，ARM64 的拒绝场景无需制品。每架构定向命令预期命中 1 项，覆盖两条连接分支。记录源码版本、原生 OS、Rust host、制品版本及摘要、退出码、实际命中数、请求协议与脱敏认证布尔值。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_corust_agent_chat_wire_does_not_enable_model_sources
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_corust_agent -- --ignored --exact --nocapture
```

本轮未执行 Cargo、单元测试、红绿灯或原生验收。实际命中、回环轮次和真实账户轮次均为 0。协议和认证布尔值待原生回执。
