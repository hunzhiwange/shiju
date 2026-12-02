# MiMo Code Windows 绑定连接静态记录

固定版为 0.1.17，正式发现入口为 `config/acp-runtime/windows/mimo-code-0.1.17-<arch>/mimo.exe`，参数为 `acp --pure`。下表为安装合约中的 EXE 摘要。 [安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/mimo-code.json) · [前序制品记录](../../windows/mimo-code.md)

| 原生 Rust host | 发行归档 | EXE SHA-256 | 本轮证据 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `mimocode-windows-x64.zip` | `6660d301a5d934f6c87ea5039a2a5bf52fe8e088c6c66c40c0ca50c86f575650` | 静态核对，回环与真实账户待验 |
| `aarch64-pc-windows-msvc` | `mimocode-windows-arm64.zip` | `3a0c7826b3156193daff3f8bad90c1c3802fcd7646ab63ed4ecc1a3be884b1e4` | 静态核对，回环与真实账户待验 |

- 共享修复 `5fe52fb082` 将旧的 ACP 绑定连接统一拦截改为按受审驱动和连接协议准入。MiMo 的正式协议分派为 Chat，受管驱动用 `@ai-sdk/openai-compatible`，预期模型端点为 `/v1/chat/completions`。Windows 两架构的发行合约均关闭 `session_model` 和 `cli_local`，受管配置另有 Windows 沙箱门禁。 [正式协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [MiMo 受管驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs)
- 原生供应商场景先通过网关保存并选择合成 API key 连接。Chat → Chat 匹配客户端协议，夹具预期因平台门禁在 `session_model` 选择阶段拒绝，回环推理请求为零。前序任务 13 仍缺两架构固定的 stdio-only 补丁 PE、AppContainer 请求级私有 IPC 和受控配置读取。补齐后，从正式聊天入口验收首轮工具调用、同一调用 ID 和工具结果回放、同会话续轮、取消、撤权及零新增推理。独立 `cli_local` 对照还需覆盖无桌面上下文与续接的显式完全访问授权，再以适配器自有配置验证。 [选模准入](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [Windows 隔离缺口](../../windows/mimo-code.md)
- ChatGPT GPT-6.1 Sol 当前预期在网关本机连接授权阶段失败，回环推理请求为零。任务 6 的原生授权验收完成后，先验证 MiMo 平台门禁，再验证协议合同。当前中继合同未给 MiMo 提供 Chat → Responses 的绑定路由。真实账户证据独立留存。 [本机授权门禁](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [启动路由](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)
- 公共夹具先暂存制品并调用正式注册表发现。当前复制逻辑以普通目录创建 `config/acp-runtime/windows`，Windows 正式发现要求该目录具有受保护的私有 DACL。任务 8 或任务 136 应在暂存拷贝前重用生产私有目录助手创建该目录，并保留正式发现的复验。否则用例可能在运行两项对照前就因找不到受审入口退出。 [公共夹具入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 制品发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [私有目录助手](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

统一回归时在两个架构分别核对 `rustc -vV`，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应的无凭据正式安装目录树，并运行下列命令。每架构预期命中 1 项，包含两条独立分支。记录源码和实际主机、版本、摘要、退出码、命中数、请求协议及脱敏认证布尔值。当前两条拒绝分支均以零推理为期望，认证和协议没有实测值。本轮未执行 Cargo、单元测试或实机验收。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/mimo-code.json)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_mimo_code -- --ignored --exact --nocapture
```
