# VT Code Windows 模型连接静态记录

| 原生 Rust host | 受管安装合约 | 启动条件 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 官方 VT Code `0.183.0`，`vtcode.exe acp`，入口 SHA-256 `ed46491ffe0c9c659e8cb78c4b467a740a3574b48d863984f44f2034ffd448b5` | 原包可受管安装，`session_model` 与 `cli_local` 均关闭。缺受审补丁制品和 Windows 隔离中继 |
| `aarch64-pc-windows-msvc` | 合约为 `pending`，缺同版本的受审原生制品及入口摘要 | 两种来源均关闭。取得受审制品后仍需补齐 Windows 隔离中继 |

前序 Windows 深度接入任务 14 已记录原包的源码提交 `4fd8e47a885c1224f122bde8b52f293071240525`、x64 ZIP 摘要以及安装校验。该版本原包的 `session/new` 忽略 `mcpServers`。VT Code 驱动按 `openai-chat` 配置所选模型，Windows 分支在写私有配置、绑定中继或启动进程前直接拒绝。隔离启动仍需复用现有 Windows DACL、重解析点屏障和 LPAC 私有进程，接入受控 IPC 及工具审批。 [Windows 制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/vtcode.json) · [前序回执](../../windows/vtcode.md) · [VT Code 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs)

| 独立分支 | 当前源码预期 | 网关回归断言 |
| --- | --- | --- |
| API key 原生 Chat | 创建并选中回环连接后，正式选模路由以 `UnsupportedCli` 拒绝 Windows `session_model` | 错误和阶段匹配，推理请求为零 |
| ChatGPT GPT-6.1 Sol | 当前 Windows 正式网关关闭 `chatgpt-token-sharing` | 建立连接时拒绝，推理请求为零 |

共享提交 `5fe52fb082` 将旧的绑定连接统一拒绝改为受审驱动与协议准入。API key 分支独立于 Windows ChatGPT 授权。任务 6 补齐 Windows 登录证据后，ChatGPT 分支仍先经过 VT Code 的 Windows 能力门槛。在具备受审启动条件且沿用 Chat wire 时，ChatGPT 的 Responses 合同要求原生协议匹配，预期在协议层拒绝，须从正式选模入口复核。 [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [ChatGPT 门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

已登记的 `acp_bound_windows_vtcode` 读取本卡独立夹具。任务 8 或 136 需在共有解析器接入 Windows 无制品的 ARM64 场景，仅允许选模拒绝和连接拒绝。当前解析器会校验整份夹具，因此 `missing reviewed runtime metadata` 同时挡住 x64 入口。x64 暂存也需在复制文件前通过现有 Windows 私有目录助手创建 `config/acp-runtime/windows`，以便生产发现核验受保护 DACL、入口、摘要及 PE 架构。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [Windows 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/vtcode.json) · [共有测试夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

共有接线补齐后，分别在两种 Windows 原生架构核对 Rust host。x64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据制品目录，按夹具路径放置 `vtcode.exe`，记录其实际版本和摘要。ARM64 当前场景无需制品。每架构预期命中 1 项，包括两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vtcode -- --ignored --exact --nocapture
```

受审补丁制品和隔离中继可用后，接入 API key 正向回环，核对两轮回复、工具审批、同一工具 ID 与结果回放、取消和撤权后零新增请求。`cli_local` 用独立原生配置验证。真实账户单独在获授权环境取证。

本轮未运行 Cargo、测试或 Windows 实机验收，红灯与绿灯均待回归。实际测试数为 0。两架构的退出码、请求协议、脱敏认证布尔值、回环回复和真实账户回执均待采集。
