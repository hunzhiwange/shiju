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

两台原生 Windows 主机分别执行 `rustc -vV`，核对对应 EXE 的版本与 SHA-256。按夹具中的相对路径将固定制品暂存到无凭据目录，设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。任务 136 需在共用夹具复制制品前，用现有 `windows_private_dir::create_or_verify` 创建子进程暂存树的 `config/acp-runtime/windows`。当前共用复制逻辑用普通目录创建，复制内容时也不会保留源目录的受保护 DACL，正式发现会先停在私有目录检查。 [共用复制入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 私有目录实现](../../../../../crates/libs/config-runtime-paths/src/windows_private_dir.rs)

从仓库根目录运行以下定向入口。每台预期匹配 1 个测试入口，分别运行 2 个独立拒绝场景。记录源码版本、实际 host、制品版本和摘要、命令、退出码、有效测试数及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。拒绝场景预期零推理请求，届时将实际推理协议与认证记为不适用。回环成功与真实账户成功待各自原生回执。

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_omp -- --ignored --exact --nocapture
```
