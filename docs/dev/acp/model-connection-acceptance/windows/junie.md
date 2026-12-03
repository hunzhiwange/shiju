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

已登记的 `acp_bound_windows_junie` 会读取双架构独立夹具。2026-12-03 接续核对：当前共享 `copy_runtime` 已在复制 `config/acp-runtime/windows` 时调用 `windows_private_dir::create_or_verify`，并有 `DirectoryGuard::open_private` 对照断言。旧记录的暂存根 DACL 接线缺口已消除；该共享工作区改动由其所有者提交，本卡不重复修改或提交，原生运行结果仍待统一回归。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应架构的无凭据安装树，每架构预期命中 1 项集成用例并覆盖两个独立的拒绝阶段。 [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [Windows 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/junie.json) · [公共暂存入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

本卡现有启动拒绝用例使用 `AcpLaunchProfile::new`，当前 Windows 构造器会先因非 GLM 私有目录门槛返回错误，无法到达 Junie 驱动断言。本轮改为先验证 Junie 自身构造拒绝，再仅用 GLM 的既有 DACL 构造器建立测试夹具以触达独立驱动门槛；未开放 Junie 生产构造路径。补充环境、命令、参数、目录内容不变及 profile 释放后目录回收断言；两个模型来源分别经过正式来源校验和安装器启动门槛；另加原生 Chat 端点/鉴权正向与 Responses 转换拒绝对照。这些均为待运行的单元断言，不能作为原生模型成功回执。

实施仍阻塞于前序 Windows 深度接入任务 17/53 的受控宿主通道：`spawn_isolated_stdio(executable, args)` 只有离线 LPAC 与私有标准流，没有 Junie 所需的单端口模型/MCP 转接及受限文件视图。Linux Unix relay 不能等价替代；普通宿主启动不能兑现现有隔离合同。需任务 53 提供受控通道及生命周期接线，再由任务 17 提供同端口桥、私有模型配置和文件访问实现。API key 的拒绝回归、协议选择单元对照可独立推进，不依赖 ChatGPT 登录；正向 API key/cli_local 会话依赖上述实现。任务 6 已写 Windows 授权适配器和测试，但生产 `available_locally` 仍保留 Unix 门槛，需双架构原生授权回执后开放，再验 ChatGPT 分支。仅缺运行回执的分支待回归，尚缺桥接实现的分支继续阻塞。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_junie_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_junie -- --ignored --exact --nocapture
```

受审 Windows 隔离桥就绪后补 API key 正向回环。经正式聊天入口核对 Safe、固定模型回读、两轮回复、同一工具调用 ID 与结果回放、取消和撤权后零新增推理请求。`cli_local` 待受审隔离后以 Junie 私有模型配置独立取证。真实账户在获授权环境另验。

本轮仅静态核对和编写用例。Cargo、单元测试、红绿灯、Windows 实机回环与真实账户均未执行，实际测试数为 0。两个架构的 OS、Rust host、实测入口版本与摘要、源码提交、退出码、有效断言数、请求协议和脱敏鉴权布尔值待回归记录。
