# Windows · OMP 绑定模型连接

本轮静态核对了生产路径并补齐双架构夹具。缺少原生回执，红灯、绿灯、Cargo、单元测试、ACP 回环与真实账户均未执行，有效测试数为 0。实际 Rust host、退出码、推理协议及认证布尔值待采集。

| 原生 Rust host | OMP 18.22.0 固定发行物 | 合约 SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `omp-windows-x64.exe` | `3987213b123ff424d66aa061f916314007bcb07226fafe15da70e3abd87569d7` |
| `aarch64-pc-windows-msvc` | `omp-windows-arm64.exe` | `384667e3bec511ced2a4f5b07ae7ea8ccffd138da0e45910768161b95813e6a2` |

正式发现入口在 `config/acp-runtime/windows/omp-18.22.0-<arch>/omp.exe`，参数为 `acp`。生产入口检查私有目录、重解析点、固定文件集合、大小、摘要及 PE 架构。两架构合约当前均关闭 `session_model` 和 `cli_local`。 [固定安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/omp.json) · [发现实现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [前序任务 12 的静态记录](../../windows/omp.md)

## 连接对照

- **原生 API Key。** OMP 驱动声明 OpenAI Chat Completions，模型端点为 `POST /v1/chat/completions`。旧版曾在流入口统一拒绝 ACP 绑定连接，提交 `5fe52fb082` 改为按受管来源和协议进行校验。当前两架构夹具要求网关保存并选中 Chat API Key 连接后，在会话选模阶段因 OMP 的 Windows 来源门槛拒绝，上游推理请求为零。此路径独立于 ChatGPT 授权。 [选模门槛](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)
- **ChatGPT。** 夹具记录客户端 Chat、候选上游 Responses 与 `gpt-6.1-sol`，预期 Windows 生产入口在建立连接时返回 `unsupported model connection method`，上游推理请求为零。任务 6 的 Windows 本机账户保护已接线，生产登录仍待双架构回执。Chat 转 Responses 的可用性须在授权及 OMP 隔离就绪后另验。 [授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/omp.json)
- **受管启动。** `omp::configure` 在 Windows 上先拒绝，再进入私有配置及凭据写入路径。已受审路径写入隔离的 `PI_CODING_AGENT_DIR/models.yml`，私有 provider 为 `shiju-session`，ACP 选项为 `shiju-session/<模型别名>`，Chat 上游实际模型由绑定中继解析。现有 Windows LPAC 的离线私有 stdio 缺 OMP 所需的受限工作区及专属模型和 MCP 回环。前序任务 12 补齐这条路径后，分别验收所选连接、别名、两轮、工具结果的同一调用 ID、重开、取消与撤权。若届时开放 Windows `cli_local`，再用 OMP 自有的私有配置验证该来源。 [OMP 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs) · [驱动门槛用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/omp_tests.rs) · [前序隔离缺口](../../windows/omp.md#共享接线复核)

## 统一回归

两台原生 Windows 主机分别执行 `rustc -vV`，核对对应 EXE 的版本与 SHA-256。按夹具中的相对路径将固定制品暂存到无凭据目录，设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。2026-12-03 续查时，共享工作区的 `copy_runtime` 已对目标 `config/acp-runtime/windows` 调用 `windows_private_dir::create_or_verify`；旧记录中的普通目录创建断点已在当前代码消除。该共享改动由其他任务持有，本卡不重复修改，统一回归仍需核对合入版本及原生 DACL。 [共用复制入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 私有目录实现](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

从仓库根目录运行以下定向入口。每台预期匹配 1 个测试入口，分别运行 2 个独立拒绝场景。记录源码版本、实际 host、制品版本和摘要、命令、退出码、有效测试数及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。拒绝场景预期零推理请求，届时将实际推理协议与认证记为不适用。回环成功与真实账户成功待各自原生回执。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_omp -- --ignored --exact --nocapture
```

## 2026-12-03 任务 96 快速续查

本卡保持已阻塞，阻塞范围仅为正向运行实施。固定 PE 安装与发现已交付，共享夹具的私有目录创建也已在当前工作区补齐；这两项不再作为缺失实施输入。正式来源能力仍由 Windows 合约返回 `(false, false)`，OMP `configure` 仍先返回 `WINDOWS_SANDBOX_UNAVAILABLE`，ACP 宿主的 `managed_workspace_io` 仍限定 Darwin ARM64。共享 LPAC `spawn` 只有 Job、EXE、参数接口，未提供 OMP 工作区、私有模型状态及唯一模型/MCP 回环端点边界。

可独立推进的拒绝分支已补测试：修复通用测试 profile 在 Windows 上先因 ACL 门槛失败的问题，测试借用现有 GLM 私有目录构造器，直接验证 OMP 的平台拒绝；生产 OMP profile 与能力保持关闭。强化拒绝前后命令、参数、环境、私有文件、会话模型 ID 和持久状态均不变，以及 profile 丢弃后目录清理。另补两种来源均在来源门槛拒绝、Chat 与 Responses 上游都不改变 OMP Chat 线协议的独立用例。测试位于 `omp_tests.rs`，不修改共有生产驱动。

原生 API Key 正向分支所缺输入：Windows 深度接入任务 12/共享任务 53 提供受审 OMP 启动路径，将本次只读工作区、私有状态、精确模型/MCP 端点绑定到受控执行接口，并在 ACP 宿主接入；随后才能编写真实正向夹具而不伪造能力。普通 Job 无法提供文件/网络边界，离线 LPAC 无法承载 HTTP 回环，Darwin Seatbelt 启动器不是 Windows 等价路径。ChatGPT 正向分支另外缺任务 6 的生产授权回执；不阻断 API Key 拒绝分支。双架构 Windows 原生环境用于后续回归，不把本轮未验证单独当成实施阻塞。

本轮未运行 Cargo、测试或实机验收，有效运行数为 0，退出码无。统一回归先在两架构执行下列驱动测试，再执行上文绑定连接入口；预计驱动过滤命中 3 项，绑定入口命中 1 项、含 2 个拒绝场景，实际数量须以运行输出为准。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_omp_
```
