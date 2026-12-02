# Stakpak Windows 模型连接静态记录

| 原生 Rust host | 受管安装合约 | 生产模型来源 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 Stakpak `0.3.88`，入口 `config/acp-runtime/windows/stakpak-0.3.88-x86_64/stakpak.exe acp`，入口 SHA-256 `84962b28a1959ab1d6529046ab75f07f7553e2f7aa7fe68ef8377d7604dda5de` | `session_model` 和 `cli_local` 均关闭，缺受审隔离启动 |
| `aarch64-pc-windows-msvc` | 合约为 `pending`，缺同版本的受审原生 PE、归档及入口摘要 | 两种来源均关闭，仍需隔离启动 |

x64 制品来自固定源码 `d3eba6f502a79b993b826ef3ab4065eec9e38dfa`，前序任务 15 已记录归档和入口的静态校验。原版 `session/new` 忽略 `mcpServers`。现有 Windows LPAC 提供离线进程与私有 stdio，受管 Stakpak 还缺宿主侧模型和 MCP 转发及兼容 Windows 管道的受控桥。正向路径需复用现有 DACL、重解析点检查、私有进程和工具审批。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/stakpak.json) · [前序安装与隔离记录](../../windows/stakpak.md)

## 连接对照

共享提交 `5fe52fb082` 把已绑定 ACP 连接在聊天入口的统一拒绝改为来源和协议校验。Windows 生产选模先检查来源能力。Stakpak 的启动配置也在 Windows 上先拒绝，阻止写入私有配置与绑定凭据。已受审平台的驱动在私有 `.stakpak/config.toml` 和 `.stakpak/cache/models.json` 写入 `shiju-session` Provider、精确模型别名与会话中继令牌。客户端 wire 为流式 Chat Completions，请求路径为 `/v1/chat/completions`。 [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Stakpak 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs)

| 独立分支 | 当前静态预期 |
| --- | --- |
| API key · Chat → Chat | 建立并选择回环连接后，正式会话选模以 `UnsupportedCli` 拒绝，上游推理请求为零。此分支独立于 Windows ChatGPT 授权 |
| ChatGPT GPT-6.1 Sol · Chat → Responses | Windows 正式网关当前关闭 `chatgpt-token-sharing`，建立连接时返回 `unsupported model connection method`，上游推理请求为零。任务 6 的原生授权交付后，先复核同一选模门槛，再独立验收合约允许的流式文本与工具请求 |
| 原生 `cli_local` | Windows 当前关闭该来源。受控启动交付后，用 Stakpak 自有的私有配置另验 |

共享中继合同要求 ChatGPT 目的端为流式 Responses，跨协议仅允许文本、工具和流式能力。GPT-6.1 Sol 在 Stakpak 上的实际可用组合待验证。 [ChatGPT 门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [传输合同](../../../../../crates/libs/model-transport/src/routing_selection.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/stakpak.json)

## 统一回归

已登记的 `acp_bound_windows_stakpak` 使用本卡夹具。任务 136 需在共用解析器中允许 Windows 缺制品架构仅覆盖连接和选模拒绝。当前 ARM64 缺制品条目会使整份夹具以 `missing reviewed runtime metadata` 提前拒绝。x64 制品复制前也需用 `windows_private_dir::create_or_verify` 创建暂存树的 `config/acp-runtime/windows`，使正式发现可校验受保护 DACL、摘要与 PE 架构。 [入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共同夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [私有目录](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

共有接线补齐后，在两种原生 Windows 主机执行以下命令。x64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据制品目录，按夹具相对路径放入原版 EXE，并记录实际版本与摘要。ARM64 的拒绝场景无需制品。每架构的定向集成入口预期命中一项，包含两个独立拒绝分支。保留实际 host、源码版本、退出码、有效测试数、执行阶段及脱敏 `acp-bound-result`。零请求时协议和上游认证记为不适用。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_stakpak_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_stakpak -- --ignored --exact --nocapture
```

受审启动交付后，经正式聊天入口先验 API key 的 Chat 正向连接。记录两轮回复、工具审批、同一工具 ID 和结果回放、取消及撤权后的零新增请求。随后验收独立授权的 ChatGPT 分支，将回环与获授权账户分别留证。

本轮未执行 Cargo、单元测试、红灯、绿灯或实机验收，实际测试数为 0。两架构的运行版本与摘要、退出码、推理协议、认证布尔值、回环和账户回执均待采集。
