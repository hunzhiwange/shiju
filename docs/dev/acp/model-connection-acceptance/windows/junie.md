# Junie Windows 模型连接静态记录

| 原生 Rust host | Junie 26.11.2（4100.5）归档 | 清单中的 `junie/junie.exe` SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `junie-release-4100.5-windows-amd64.zip` | `45003c732e9c1f6de55bb1e6d62bb1ae04adfa69f5e1f8affbec84365859191a` |
| `aarch64-pc-windows-msvc` | `junie-release-4100.5-windows-aarch64.zip` | `ee70ea08825619e994466dd6d8184bef7bd22fa0552d0bf667433d9f842da625` |

正式安装合约使用 `junie.exe --acp=true`，校验整树摘要、启动器和随包 JVM 的 PE 架构。前序任务 17 已记录两个 ZIP 的静态核对结果，并提供安装、版本和 ACP `initialize` 探针。ShiJu 的受管 Junie 配置使用 `custom:shiju`、`OpenAICompletion` 和 `/v1/chat/completions`，会话在应用模型前回读 `brave_mode=off`（Safe）。JetBrains 文档列出 BYOK 和自定义模型支持，配置也接受 `OpenAIResponses`、`Google` 和 `Anthropic`。ShiJu 当前的 Junie 驱动协议分派为 Chat。 [Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/junie.json) · [前序 Windows 记录](../../windows/junie.md) · [官方发行](https://github.com/JetBrains/junie/releases/tag/4100.5) · [CLI 参数](https://junie.jetbrains.com/docs/parameters.html) · [自定义模型](https://junie.jetbrains.com/docs/custom-llm-models.html)

## API key 原生 Chat

共享修复 `5fe52fb082` 将旧聊天流的统一拒绝改为按受审平台驱动和连接协议准入。两架构的 API key 夹具要求网关先创建并选中回环 Chat 连接，再由会话选模返回 `UnsupportedCli`，推理请求为零。这条路径独立于 Windows 本机 ChatGPT 登录。Windows 安装合约关闭 `session_model` 和 `cli_local`。前序任务 17 记录的启动阻塞是 Junie 需要经隔离的同端口模型和 MCP 桥，并依赖受控的文件访问。现有离线 LPAC 和私有标准流仍缺这一通道，驱动会在设置中继凭据前拒绝 Windows 启动。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Junie 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/junie.rs) · [Windows 隔离缺口](../../windows/junie.md)

## ChatGPT GPT-6.1 Sol

当前正式 Windows 连接方法受任务 6 的本机授权门槛限制，夹具预期 `chatgpt-token-sharing` 在创建连接时拒绝且上游推理请求为零。授权与 Junie 平台门槛分别满足后，仍须验证协议准入。按当前 Chat 分派与只接受原生协议的绑定准入，Chat → Responses 预期在选模时拒绝。Windows 原生授权、协议拒绝和真实账户均待取证。 [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

## 统一回归

已登记的 `acp_bound_windows_junie` 会读取双架构独立夹具。共享测试入口在复制制品前需用现有 Windows 私有目录助手创建暂存树的 `config/acp-runtime/windows`。生产发现要求该根具有受保护 DACL，当前复制入口以普通目录创建此根，预期在制品发现阶段先失败。此接线由公共验收入口所有者或任务 136 收口。原生回归时将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应架构的无凭据安装树，每架构预期命中 1 项集成用例并覆盖两个独立的拒绝阶段。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [Windows 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/junie.json) · [公共暂存入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_junie_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_junie -- --ignored --exact --nocapture
```

受审 Windows 隔离桥就绪后补 API key 正向回环。经正式聊天入口核对 Safe、固定模型回读、两轮回复、同一工具调用 ID 与结果回放、取消和撤权后零新增推理请求。`cli_local` 待受审隔离后以 Junie 私有模型配置独立取证。真实账户在获授权环境另验。

本轮仅静态核对和编写用例。Cargo、单元测试、红绿灯、Windows 实机回环与真实账户均未执行，实际测试数为 0。两个架构的 OS、Rust host、实测入口版本与摘要、源码提交、退出码、有效断言数、请求协议和脱敏鉴权布尔值待回归记录。
