# Grok Build Windows 模型连接静态记录

前序任务 24 已接入 Grok Build 1.0.77 的双架构固定 PE 合约，正式安装、发现和入口校验使用 `grok.exe agent stdio`。合约中的版本和摘要用于回归暂存。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/grok.json) · [前序制品与隔离记录](../../windows/grok.md)

| 原生 Rust host | 构建标识（静态） | 合约中的 EXE SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `1.0.77 (50ca579fa996)` | `6b757512d240a6439535ca75aad039e581d00f17ba8e937112fd0dbaadf1bc81` |
| `aarch64-pc-windows-msvc` | `1.0.77 (50ca579fa996)` | `ab4e5fddcd9f189fb379405a8fbfda43edf38dbbe893d302c0df697d180a6034` |

共享提交 `5fe52fb082` 将旧版 `stream_inner` 对绑定连接的统一拒绝改为按受审能力与原生端点准入。Grok 驱动固定使用 Chat Completions。已受审平台将所选工具模型写入私有 TOML，模型请求经回环 `/v1/chat/completions` 转发，子进程使用会话中继令牌。绑定路由只接受匹配的原生协议端点，保留 xAI Chat Completions 端点边界。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Grok 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/grok.rs)

Windows 安装合约关闭 `session_model` 和 `cli_local`。Windows 驱动在写入模型状态和中继配置前拒绝启动。前序 Windows 任务 53 仍需将私有目录 DACL、重解析点防护和进程隔离接到 Grok 状态，并为 Unix 专用的投影文件打开及锁提供受审的 Windows 等效实现。 [前序接线缺口](../../windows/grok.md#任务-53-接线与回归)

| 独立分支 | 两架构静态预期 |
| --- | --- |
| xAI 同协议 API key，Chat → Chat | 网关建立并选中回环连接后，会话选模因 `UnsupportedCli` 拒绝。预期上游推理请求为零。此分支独立于 ChatGPT Windows 登录。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前正式 Windows 网关在建立连接时返回 `unsupported model connection method`。预期上游推理请求为零。任务 6 补齐本机授权后，仍需通过 Grok Windows 模型来源门槛。Chat → Responses 在当前绑定准入合同下不适用，实际协议拒绝阶段待回归。 |
| `cli_local` | 待受审隔离与原生回执支持后，用 Grok 自有私有配置独立回归。 |

ChatGPT 的本机授权门槛与 Grok 平台和协议门槛按各自阶段核对。 [ChatGPT 授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)

## 统一回归

已登记的 `acp_bound_windows_grok` 读取独立双架构夹具。运行时元数据固定到受审安装入口。Windows 公共验收入口需在复制 EXE 前用 `windows_private_dir::create_or_verify` 建好隔离暂存中的 `config/acp-runtime/windows`，生产发现会校验该根的 DACL。当前普通目录复制会在发现环节先遇到私有目录校验，公共接线由任务 136 收口。接线就绪后，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向本架构的无凭据安装树。每架构预期集成过滤命中 1 项，分别覆盖两个拒绝阶段。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/grok.json) · [公共暂存](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 生产发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_grok_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_grok -- --ignored --exact --nocapture
```

受审 Windows 隔离投影就绪后，先通过正式聊天入口验证 xAI 同协议流式回环。核对同一会话的两轮回复、同一工具调用 ID 与结果回放、取消关闭推理流、错来源和撤权后零新增请求。真实账户仅在获授权环境单独取证。原生回归按架构记录 OS、Rust host、制品版本和摘要、源码提交、命令、退出码、有效断言数及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。拒绝分支若观测到零请求，实际推理协议与鉴权布尔值记为不适用。

本轮仅完成静态核对和用例编写。Cargo、单元测试、红灯、绿灯及原生验收均未执行，实际测试数为 0。两个架构的退出码、请求协议、鉴权布尔值、原生回环与真实账户结果均待取证。
