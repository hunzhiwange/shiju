# TRAE CLI · Windows 模型连接静态记录

任务 51 固定了双架构原版 TRAE CLI 0.121.3，入口为 `trae-cli.exe acp serve`。托管安装使用私有 DACL、重解析点检查、PE 架构与文件摘要校验。以下为合同值，原生安装、版本进程与 ACP 握手待双架构回读。 [前序任务 51](../../windows/trae.md) · [Windows 制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/trae.json)

| Rust host | 相对安装路径 | 原版 PE SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `config/acp-runtime/windows/trae-0.121.3-x86_64/trae-cli.exe` | `43038813279aba9fa2198e9a0d64b4f11febb2648b1446332a4e9ae6ce04f355` |
| `aarch64-pc-windows-msvc` | `config/acp-runtime/windows/trae-0.121.3-aarch64/trae-cli.exe` | `6576184dc5968172b48ec4a9d8fe1e7dc52fd4f5b5c4b6c63e33cf4ae6684351` |

共享提交 `5fe52fb082` 将旧 `stream_inner` 对 ACP 绑定连接的统一拒绝改为按平台启动资格和协议准入。TRAE 驱动选择 Chat Completions，私有选模配置要求工具调用和温度能力。Windows 合同的两个模型来源均关闭。正式选模先校验来源能力，Windows 驱动也会在写入 `binding.json` 或设置会话中继令牌前拒绝原版启动。探针已同步正式选模错误并覆盖旧提示和其他错误。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [TRAE 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/trae.rs)

| 场景 | 两架构静态预期 |
| --- | --- |
| 原生 Chat 协议供应商，合成 API key | 先建立并选中连接。`session_model` 在选模阶段返回 `UnsupportedCli`，回环推理请求预期为 0。此对照独立于 ChatGPT 登录。 |
| ChatGPT GPT-6.1 Sol，Responses 上游 | 当前 Windows 正式网关在连接登记阶段返回 `unsupported model connection method`，回环推理请求预期为 0。任务 6 的本机授权有原生回执后，再验证协议合同。当前绑定要求已认证的原生 Chat 路由，Responses 专用连接不满足此条件。 |
| TRAE 自有账户 `cli_local` | 在选模阶段返回 `UnsupportedCli`。原版诊断可用于区分握手与认证要求。待核实 Windows 私有配置、登录、缓存、历史和退出行为后，以独立获授权账户验证模型权益以及授权过期和撤销。Linux 已知的用户配置相对路径为 `.trae/trae_cli.yaml`，Windows 实际路径待原生确认。 |

Windows 的受管选模缺少同版受审私有入口和仅允许访问本次绑定回环端口的网络隔离。现有 Job Object 负责进程回收。结合任务 51 的共享接线要求，保留两个模型来源的门控。 [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [TRAE Linux 私有配置记录](../linux/trae.md) · [前序 Windows 深度接线](../../windows/trae.md#任务-53-共享接线)

## 统一回归

在两种原生架构分别核对 `rustc -vV`、实际安装版本、PE 摘要及文件权限。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向保留表中相对路径的无凭据安装树。共享运行器复制安装树时需由任务 136 接入现有私有目录创建入口，在复制前为 `config/acp-runtime/windows` 建立可通过正式发现校验的 DACL。端到端用例已由任务 8 登记，过滤预期精确命中 1 项，包含两个绑定场景。独立 Windows 驱动合同测试预期命中 2 项。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/trae.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共享运行器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 合同测试](../../../../../crates/libs/llm-runtime/tests/acp_trae_windows.rs)

```powershell
rustc -vV
py -3 -m unittest discover -s scripts/tests -p test_trae_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent trae --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_trae_windows
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_trae -- --ignored --exact --nocapture
```

受审入口接通后，先从正式聊天入口运行原生 Chat 对照。补验同一会话两轮、工具调用和结果回放的 ID、取消后上游流关闭、错误来源及连接撤权后零新增请求。原版 `cli_local` 使用独立私有配置和供应商账户复验。ChatGPT 单独记录授权和协议边界。各架构分别留存实际 OS、Rust host、源码版本、制品版本与摘要、退出码、有效用例数、请求协议及脱敏认证布尔值。零推理请求时协议和认证字段记为不适用，回环与真实账户分别留证。

本轮未执行 Cargo 检查、编译、单元测试、红绿灯或原生验收。双架构实际运行用例数为 0，退出码、请求协议、认证及账户权益均待验。
