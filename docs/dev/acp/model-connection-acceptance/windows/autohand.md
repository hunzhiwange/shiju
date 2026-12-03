# Autohand Code Windows 模型连接静态记录

| 原生 Rust host | 正式安装入口（相对于 `config/acp-runtime/windows`） | 本轮原生回执 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `autohand-0.9.11-x86_64/autohand.exe` | 待采集 |
| `aarch64-pc-windows-msvc` | `autohand-0.9.11-aarch64/autohand.exe` | 待采集 |

任务 28 的安装合约固定 v0.9.11 的独立 Bun PE，双架构入口使用 `--acp`。正式发现核对私有根 DACL、重解析点、入口摘要和 PE 架构。两种制品均提供 `cli_local`，制品合约中的 `session_model` 为 `false`。现有补丁校验并修改 npm 的 JS 入口，Windows 安装使用的 PE 缺少对应的受管补丁。共享 Windows 私有启动目录当前只准入 GLM。正向绑定连接仍需 Windows 深度接入任务 53 的受审制品与私有启动边界。 [安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/autohand.json) · [生产发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [前序制品记录](../../windows/autohand.md) · [私有启动](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

## 正式入口与分支

共享修复 `5fe52fb082` 将旧版聊天流的统一拒绝改为按受审来源与绑定协议校验。Autohand 的正式驱动固定使用 Chat。共有驱动生成私有 `AUTOHAND_HOME` 和 `AUTOHAND_CONFIG`，使用会话中继令牌请求 `/v1/chat/completions`。已有用例覆盖配置回收及中继令牌失效，私有历史复用限于 Darwin arm64。Windows 的绑定路径当前在写入这份会话配置之前被拒绝。 [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [私有配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/autohand.rs) · [驱动用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/autohand_tests.rs)

| 分支 | 双架构静态预期 |
| --- | --- |
| API key，Chat → Chat | 网关保存并选中连接，`session_model` 选择以 `UnsupportedCli` 拒绝，预期零推理请求。此分支独立于 ChatGPT 本机授权。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | Windows 的生产连接入口仍关闭，夹具预期连接阶段返回 `unsupported model connection method`，推理请求为零。任务 6 的本机授权开放后，还需单独核对 Autohand 启动与协议准入。当前绑定路由传入空转换表，Chat → Responses 缺少放行依据。 |
| `cli_local` | 前序探针使用单独的 `AUTOHAND_HOME`、`AUTOHAND_CONFIG` 和合成回环凭据，经正式聊天入口覆盖 Code Mode 目录、`tool_search` 的调用 ID 与结果回放、回复及来源回读。原生执行待验。探针的直出对照覆盖握手。 |

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/autohand.json) · [会话选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [ChatGPT 本机授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [本地配置探针](../../../../../scripts/acp_windows/autohand.py)

## 统一回归

已登记的 `acp_bound_windows_autohand` 读取双架构夹具并按正式发现验证入口。共享提交 `20f8c0ed88` 已在 `copy_runtime` 复制运行时前，通过现有 Windows 私有目录助手创建 `config/acp-runtime/windows`，并在跨后端回归中补写 DACL 打开及文件回读断言；原有普通目录暂存阻塞已消除，原生执行仍待回归。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向本架构的无凭据安装树后，下列集成过滤在各架构预期命中 1 项，分别检查两个拒绝阶段。前序深度探针运行到受管来源缺口时预期以 `autohand_windows_reviewed_session_model_unavailable` 结束，记录其中独立的 `cli_local` 回环结果。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有暂存](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 私有目录助手](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_autohand_keeps_chat_wire_protocol_for_responses_connections
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_autohand -- --ignored --exact --nocapture
py -3 scripts/verify_acp_windows.py --agent autohand --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

受管制品与私有启动接通后，在正式聊天入口验收原生 Chat API key 的两轮回复、同一工具调用 ID 和结果回放、取消断流及撤权后旧会话令牌失效。补录实际 host、源码版本、运行时版本、制品摘要、命令、退出码、用例数、执行阶段、请求协议和认证布尔值。零请求分支的上游协议和认证记为不适用。回环和获授权真实账户各自留证。

本轮未运行 Cargo、单元测试、红绿灯或 Windows 实机验收。执行用例数为 0，退出码、实际协议与认证布尔值无观测记录。双架构回环和真实账户均待验。

## 2026-12-03 续接核对

- **仍缺实施输入。** 双架构合约仍为原版 Bun PE、`session_model: false`；`windows.rs::verify_launch` 在选定受管来源时明确拒绝。私有启动 `AcpLaunchProfile::new_for_agent` 仍仅允许 GLM。现有 `apply.py` 校验 npm 的 `dist/index.js` 及两个 JS chunk，不能用于该 PE。前序任务 28 同日记录仍要求任务 53 提供受审 Windows Node/依赖入口或双架构补丁 ZIP，以及相应的私有模型与审批接线；仅扩大目录准入不能补齐制品消费者，因此任务 112 保留已阻塞。
- **可独立回归。** API key 的连接保存、选模拒绝与零推理请求不依赖 ChatGPT 授权；`cli_local` 的默认 Code Mode、工具 ID 结果续轮及直出握手已由前序探针和用例写齐。Windows 专用协议用例位于 `drivers/autohand_tests.rs`，原版受管启动拒绝用例位于 `onboarding_autohand.rs`。沿用现有断言，不新增重复用例。
- **ChatGPT 单独等待。** 任务 6 的 Windows 本机授权生产入口仍关闭；即使该入口开放，仍需上述受管制品与私有启动，以及 `prompt.rs::acp_connection_protocol` 对 Autohand Chat → Responses 的准入依据。通用中继已有转换表，不能据此推断绑定连接入口已放行。
- 本次只静态核对并更新记录，未运行任何测试、Cargo 或实机验收；执行用例数仍为 0。受管输入交付后补齐正向绑定分支，两个架构分别执行上列回归命令，回环与真实账户各自留证。
