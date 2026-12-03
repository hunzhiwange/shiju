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

已登记的 `acp_bound_windows_vtcode` 读取本卡独立夹具。共享提交 `20f8c0ed88` 已消除旧的两项测试入口阻塞：`parse_card` 对无制品场景调用 `validate_prelaunch_rejections`，只允许连接或选模阶段拒绝，ARM64 当前夹具不会再因 `missing reviewed runtime metadata` 挡住整卡；`copy_runtime` 已在复制 Windows 文件前使用 `windows_private_dir::create_or_verify` 创建私有暂存根，生产发现继续核验 DACL、入口摘要和 PE 架构。共有跨后端入口也已包含暂存 DACL 对照。本轮仅静态核对，未执行回归。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [Windows 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/vtcode.json) · [共有测试夹具](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

现有拒绝分支已具备回归入口，分别在两种 Windows 原生架构核对 Rust host。x64 将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据制品目录，按夹具路径放置 `vtcode.exe`，记录其实际版本和摘要。ARM64 当前场景无需制品。每架构预期命中 1 项，包括两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vtcode -- --ignored --exact --nocapture
```

受审补丁制品和隔离中继可用后，接入 API key 正向回环，核对两轮回复、工具审批、同一工具 ID 与结果回放、取消和撤权后零新增请求。`cli_local` 用独立原生配置验证。真实账户单独在获授权环境取证。

本轮未运行 Cargo、测试或 Windows 实机验收，红灯与绿灯均待回归。实际测试数为 0。两架构的退出码、请求协议、脱敏认证布尔值、回环回复和真实账户回执均待采集。

## 2026-12-03 快速实施续接

- 新增双来源在模型解析前均返回 `UnsupportedCli`、Chat / Responses 上游均不改变 VT Code Chat wire 的独立 Windows 单测；加强直接驱动拒绝后的命令、参数、环境、状态无写入和请求目录回收断言。借用 GLM 的 DACL 请求目录仅用于到达 VT Code 驱动拒绝分支，不构成 VT Code 启动支持。
- 可独立推进的 x64 原包安装后选模拒绝、ARM64 无制品选模拒绝、两架构 ChatGPT 连接方法拒绝均待回归。双架构夹具已写齐，不再等待任务 8 / 136 修改解析器或暂存逻辑。
- 正向连接仍属实施阻塞：前序任务 14 的正式合约仅提供 x64 官方原包，两个来源均关闭，ARM64 为 pending。Windows 请求私有目录仍仅开放 GLM；VT Code 驱动在配置和绑定中继前拒绝，正式分派没有 VT Code Windows 请求绑定模型/MCP 桥。原包忽略会话 MCP，原版或 Unix 沙箱不能替代受审 Windows 路径。
- 所缺输入按任务 14 / 53 交接：固定版本双架构 Windows 补丁 ZIP、入口摘要和构建来源，以及请求绑定 Windows 模型/MCP 桥与技能投影接线。收到后再补 API key 正向、`cli_local` 原生配置、工具往返、取消和撤权；ChatGPT 本机授权另依赖任务 6。任务 98 因仍缺实施输入保留已阻塞，不描述为仅缺运行回执。
- 本轮未运行 Cargo、单元测试、打包或实机验收，有效测试数 0。新增 2 项与加强 1 项 Windows 驱动单测使用下列过滤命令，预期命中 3 项；上方网关用例每架构预期 1 项，含两个拒绝分支。实际计数、退出码及脱敏回执均待统一回归。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_vtcode_ -- --nocapture
```
