# GLM ACP Agent Linux 模型连接静态记录

本轮执行 0 项测试。Cargo 检查、编译、红绿灯、正式网关回环、两种架构的原生验收和获授权账户均待统一回归。以下版本、摘要、协议和预期来自仓库合同及源码。

| 原生 Rust host | 固定制品 | 待采集的运行回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | GLM 1.17.1 Linux v5，GNU x86_64 Node.js | 受管启动、Chat 回环与撤权、ChatGPT 选模拒绝、独立 `cli_local` 对照 |
| `aarch64-unknown-linux-gnu` | GLM 1.17.1 Linux v5，GNU aarch64 Node.js | 同一合同下的 ARM64 独立运行回执 |

- 正式注册表从 `config/acp-runtime/glm-acp-agent-1.17.1-model-source-v5/node_modules/glm-acp-agent/dist/index.js` 发现入口，固定参数为空。JS 入口的合同 SHA-256 为 `d0d9237bffcbd5017a0085aa3c4625c29e2b750f87c358fa9c455d3cd4cdbd98`，两架构共用该入口。发现同时校验 v5 覆盖文件。启动要求可从 PATH 解析到绝对路径的 Node.js。 [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [v5 摘要](../../../../../patches/acp-model-source/glm-acp-agent/linux-host-mcp.json) · [Linux 安装验收](../../mcp-acceptance/linux/glm-acp-agent.md)
- 受管驱动要求绑定状态目录逐级通过 POSIX 检查，所有者为有效用户、权限为 `0700`。驱动使用同一私有目录设置 `XDG_CONFIG_HOME` 和 `ACP_GLM_SESSION_DIR`，`ACP_GLM_BASE_URL` 指向会话专有回环的 `/v1`，`Z_AI_API_KEY` 承载会话中继令牌。v5 固定保留宿主审批与投影式 HTTP MCP 约束。 [GLM 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/glm_acp_agent.rs) · [v5 补丁](../../../../../patches/acp-model-source/glm-acp-agent/glm-acp-agent-1.17.1-linux-host-mcp.patch)
- 旧 `stream_inner` 统一拒绝 ACP 使用已绑定连接。共享提交 `5fe52fb082` 改为按受审入口、模型能力和端点协议准入。当前 Linux GLM 分支已接到正式入口，客户端 wire 固定为 Chat Completions。本卡沿用现有准入及协议合同。 [选模校验](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [生产分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

## 预期分支

- **Chat API key**。夹具使用正式网关和受管 GLM，以回环替代供应商。预期四次已认证的 `POST /v1/chat/completions` 流式请求。首轮读取合成的 `models.json`，检查供应商工具 ID、工具名和文件结果。第二轮检查同一工具结果和首轮回复仍在历史中。最后取消悬挂流并检查上游关闭，撤权后再次发送，预期明确拒绝且无新增推理请求。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/glm-acp-agent.json)
- **ChatGPT GPT-6.1 Sol**。绑定端点是 Responses。当前绑定选模合同要求 GLM 的原生 Chat 路由，夹具预期选模阶段返回协议不匹配且上游零推理请求。此组合按当前合同拒绝，拒绝回执仍待采集。 [绑定选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)
- **`cli_local`**。使用独立 HOME 和 GLM 自有模型配置，沿用前序 Linux 探针的独立回环对照。真实 Z.AI 账号、原生认证和付费推理仅在已获授权的私有环境单独取证。 [前序 Linux 探针](../../../../../scripts/acp_skill_coexistence/glm_acp_agent_linux_acceptance.py)

## 统一回归

在两种非 root 的 Linux GNU 原生主机各执行 `rustc -vV`，记录实际宿主、Node.js 版本和制品摘要。以正式安装路径准备完整 v5 无凭据安装树，把同架构 Node.js 放在该树的 `bin/node`，再将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该安装树。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_glm_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_glm_acp_agent -- --ignored --exact --nocapture
```

每台预期命中 2 个驱动单测和 1 个集成用例，集成用例内执行两个隔离连接场景。分别归档源码版本、命令、退出码、有效测试数与脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。成功回执记录请求协议和认证布尔值。选模拒绝收到零推理请求时，实际请求协议和认证记为不适用。
