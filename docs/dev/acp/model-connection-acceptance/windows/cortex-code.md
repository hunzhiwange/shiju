# Cortex Code Windows 模型连接静态记录

前序任务 20 核对了 Snowflake 固定版 `1.2.46+175654.6f8561fd271f` 的双架构 TAR.GZ、版本文件和 `cortex.exe` PE 机器类型。以下摘要沿用该静态记录。两架构的 Windows 合约均为 `pending`。当前生产安装器要求受审的 ZIP 或单文件 PE，Cortex 的 TAR.GZ、带 `+` 的版本目录及同版配套文件树尚未接入。原版 CLI 的签名信任、原生安装、发现和握手均待原生回执。 [Windows 前序记录](../../windows/cortex-code.md) · [受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/cortex-code.json)

| 原生 Rust host | 归档 SHA-256 | `cortex.exe` SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `ce7ecc4da11b151c3a9c0e3982e6d3e3d0d1e789093dd90885c9c3bd559a52de` | `ba6cca717dd389060aa6341bed7d9d34afbd24b126373f8f0a01e62c534d8cf6` |
| `aarch64-pc-windows-msvc` | `0b0bc51435905ba43f6f044472ab8998322fcf75764e2ef7f70687b51034bb48` | `0031a746a7c1db6c574a3a9a5e072c8536b7339ebd41b8f269c51c4eebbff955` |

## 模型来源与协议

- 官方原版入口为 `cortex acp serve`。原版 `--model` 或会话模型选项在已配置的 Snowflake 连接下选模。补齐 Windows 受管安装与工作区隔离后，使用获授权的 Snowflake 配置单独验收 `cli_local`。 [Snowflake ACP 合同](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp)
- 网关的 Cortex 客户端协议是 Chat。现有 Darwin 受审私有 Provider 固定会话模型别名，将请求发送到回环 `/v1/chat/completions`，并通过 Seatbelt 约束进程与 MCP。Windows 正式分派拒绝受管启动，驱动也在写入 `cortex-launch.json` 或注入会话中继令牌前退出。Windows 尚缺受审的 Cortex PE 入口、私有目录和重解析点校验接线，以及隔离的模型和 MCP 中继。 [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Cortex 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cortex.rs) · [私有 Provider 补丁](../../../../../patches/acp-model-source/cortex-code/apply.py) · [隔离启动器](../../../../../patches/acp-model-source/cortex-code/launcher.py)
- 旧 `stream_inner` 对 ACP 绑定连接统一拒绝。共享提交 `5fe52fb082` 改为按受审平台能力与绑定模型的原生协议准入。当前绑定选模要求原生协议匹配，Cortex Chat 与 GPT-6.1 Sol 的 Responses 路由缺少匹配。该协议限制需在任务 6 的登录授权与 Cortex 平台门槛都具备后，经正式入口复验。 [选模准入](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定路由校验](../../../../../crates/libs/llm-runtime/src/prompt.rs)

| 独立分支 | 双架构夹具预期 | 预期上游推理请求 |
| --- | --- | --- |
| 合成 API key，Chat → Chat | 建立并选中供应商连接后，在 `session_model` 选模阶段返回 `UnsupportedCli` | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | Windows 生产网关在建立连接时返回 `unsupported model connection method` | 0 |

API key 分支独立于 ChatGPT 登录。现有夹具保留两种拒绝阶段，且不附带受管运行时。预登记的 `acp_bound_windows_cortex_code` 已指向该夹具。2026-12-03 复查确认，共享提交 `20f8c0ed88` 已允许普通适配器的无制品连接及选模拒绝场景；`validate_prelaunch_rejections` 仍拒绝会话阶段和正向场景。运行入口仅在存在运行时元数据时要求制品暂存根，因此上述双架构拒绝分支不再受 `missing reviewed runtime metadata` 阻塞，可独立统一回归。此结论来自静态核对，尚无运行回执。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/cortex-code.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [ChatGPT 平台门禁](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

正向 `session_model` 仍是实施阻塞：双架构合约均为 `pending`，只有候选归档和 PE 身份；共享 Windows 安装器及安装脚本仍只接受 ZIP/裸 PE，版本路径不接受 `+`。还需前序 Windows 任务 20/共享任务 53 提供固定 TAR.GZ 配套树的受审安装、发现与入口身份，以及 Cortex 工作区、私有模型和 MCP 中继隔离，模型共有接线由任务 136 收口。裸 PE 丢失配套树，Darwin 私有 Provider 启动器依赖 Mach-O/Seatbelt，现有离线 LPAC 没有 HTTP 模型与工具代理，均无法作为等价生产路径。不得仅放开平台能力或移植 Darwin 启动配置。`cli_local` 原生 Snowflake 正向对照也须先取得 Windows 安装与隔离交付；ChatGPT 本机授权只影响其独立分支。 [前序当前阻塞](../../../../../.plans/2026-12-02-windows-acp-深度打通/20-cortex-code.md) · [安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

## 待统一回归

在两种原生架构分别核对 Rust host。Windows 定向单测共 3 项，覆盖两种模型来源门控、Chat 分派及驱动拒绝时不写入私有配置。现有用例已覆盖当前实施边界，本轮不重复新增。端到端过滤每架构预期命中 1 项，含两个独立拒绝场景，无需设置受审运行时暂存根。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_cortex_code_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_cortex_code -- --ignored --exact --nocapture
```

双架构受审制品与隔离接通后，从正式聊天入口补 API key 正向回环，核对两轮回复、同一工具 ID 与结果回放、取消及撤权后零新增推理。使用获授权的原生 Snowflake 连接另作对照。逐架构记录源码及制品版本、退出码、实际命中数、协议、脱敏认证布尔值和执行分支。

本轮未执行 Cargo、单测、红绿灯或 Windows 实机验收。实际执行测试数为 0。两架构均无回环成功、真实账户成功或运行时退出码回执。
