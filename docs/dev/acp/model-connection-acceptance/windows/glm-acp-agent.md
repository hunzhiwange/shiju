# GLM Agent Windows 模型连接静态记录

两种原生宿主 `x86_64-pc-windows-msvc` 和 `aarch64-pc-windows-msvc` 均使用 `glm_compat` 合约。网关发现固定 npm 包 `glm-acp-agent@1.17.1` 的 v3 受管 JS 入口并检查合约摘要，传递空参数。Windows ACP 进程使用由生产入口解析的同架构 `node.exe`。两个架构共用 `dist/index.js`，合约 SHA-256 为 `d0d9237bffcbd5017a0085aa3c4625c29e2b750f87c358fa9c455d3cd4cdbd98`。Node 版本、PE 摘要、安装后依赖树和实际进程身份仍待原生核对。 [Windows 合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/glm-acp-agent.json) · [前序制品与隔离记录](../../windows/glm-acp-agent.md)

旧版 `stream_inner` 对已绑定供应商连接的 ACP 统一拒绝。共享修复 `5fe52fb082` 将校验移到按平台能力、工具能力和原生端点准入的路径。Windows 受管 GLM 驱动使用 Chat Completions，向同一私有绑定目录设置 `XDG_CONFIG_HOME` 与 `ACP_GLM_SESSION_DIR`，并验证绑定目录及凭据子目录的 DACL 和重解析点。子进程使用会话中继令牌连接回环 `/v1`。驱动用例覆盖 Chat 协议选择、私有 DACL 和中继配置，并沿用现有的额外参数、非私有目录和 junction 拒绝场景。实际 Node 进程隔离及 Job 回收仍待双架构取证。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [启动驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/glm_acp_agent.rs) · [驱动用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/glm_acp_agent_tests.rs)

| 分支 | 两架构预期 |
| --- | --- |
| API key，Chat → Chat | 经正式网关和真实 GLM Agent 运行回环。预期四次通过身份验证的 `POST /v1/chat/completions` 流式请求。首轮读取合成 `models.json`，核对原工具 ID、工具名和结果。第二轮核对首轮回复和同一工具结果的回放。取消悬挂流并检查上游关闭，再撤权并确认重试零新增推理请求。独立于 ChatGPT 登录。 |
| API key，Chat → Responses | 固定 Chat 客户端与仅 Responses 的供应商端点在当前合同下不匹配。预期选模阶段拒绝，零上游推理请求。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前正式 Windows 网关的本机授权门槛预期在建立连接时拒绝，返回 `unsupported model connection method`，零上游推理请求。任务 6 取得本机授权后，另行验证协议边界及实际拒绝阶段。 |
| `cli_local` | 受管入口发现后会发布此来源。另用隔离的 GLM 自有配置回归，核对实际会话和凭据作用域。 |

Windows MCP 投影和技能视图的前序缺口由 Windows 深度接入任务 53 处理。此夹具使用 GLM 内置只读工具，回归场景无需宿主 MCP 挂载。真实供应商账户在已获授权的环境另行取证。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/glm-acp-agent.json) · [ChatGPT 本机授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

在两台原生架构宿主分别运行。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据暂存树，其中 `bin/node.exe` 必须与宿主架构匹配，`config/acp-runtime/glm-acp-agent-1.17.1-model-source-v3` 包含完整受管安装。已登记的集成过滤每台预期命中 1 项，涵盖上表三个绑定场景。使用正式聊天入口另行核对错误来源或错误供应商选择的现有拒绝阶段与零推理请求。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_glm_acp_agent_
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib glm_state_directory_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_glm_acp_agent -- --ignored --exact --nocapture
```

本轮 Cargo、单元测试、红灯、绿灯和原生验收均未执行，实际测试数为 0。回归分别保存 OS、Rust host、运行时及 Node 版本和摘要、源码提交、命令、退出码、有效用例数、执行分支和脱敏的 `acp-bound-result`、`acp-bound-runtime`。拒绝分支若观测到零推理请求，实际推理协议及鉴权布尔值记为不适用。
