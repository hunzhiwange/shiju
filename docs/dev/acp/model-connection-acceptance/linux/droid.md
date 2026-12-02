# Factory Droid Linux 模型连接静态记录

源码基线为 `e415ed7b76`。本轮实际运行 0 项。红绿灯、Cargo 检查与编译、单元测试、原生回环和真实账户验收均待统一回归。

| 原生 Rust host | 正式安装合约 | 原版 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Factory Droid 1.9.0，供应商 Linux x64 baseline | `205b94a003aec97a2343212ad40bc378bc0bdbf6d7826bd6e07372b2b3ec5cec` |
| `aarch64-unknown-linux-gnu` | Factory Droid 1.9.0，供应商 Linux ARM64 | `a5e5c1f0465d4ee73fbac38e444716f5dcafe68afb862a846a978a93f8c0ae97` |

前序任务 20 的正式安装树提供 `config/acp-runtime/droid-1.9.0-cli-linux-v1/droid`，以 `exec --output-format acp` 启动。双架构夹具用 `installed` 校验原版摘要及注册表发现的绝对入口。补丁候选位于独立的 `droid-1.9.0-model-source-linux-v2` 目录，仍缺两架构的宿主文件、网络与会话工具隔离证据。 [Linux 制品清单](../../../../../patches/acp-model-source/droid/linux.json) · [前序安装与隔离记录](../../mcp-acceptance/linux/droid.md)

## 连接与审批边界

共享提交 `5fe52fb082` 将旧 `stream_inner` 对 ACP 绑定连接的统一拒绝改为按平台、模型能力和协议准入。Droid 共有驱动固定使用 `generic-chat-completion-api` 和回环 `/v1/chat/completions`，在会话私有 `settings.json` 中为主模型和规划模型设置中继令牌，沿用 Factory Home、Airgap、禁用钥匙串及动态配置。Linux 的正式驱动分派未注册 Droid 的 `session_model`，选模先返回 `UnsupportedCli`。现有桌面 `cli_local` 路径要求当前有效的全访问授权。受限模式与会话 Skill、MCP 继续受 Linux 隔离门控。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Droid 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/droid.rs) · [桌面审批](../../../../../crates/libs/llm-runtime/src/acp/request.rs)

- API key 的 Chat → Chat 与原生协议匹配。双架构夹具预期由正式入口在选模阶段拒绝，推理上游零请求。补齐宿主隔离并获准接入后，仍需回归两轮、同一工具调用 ID 与结果回放、取消和撤权后零新增推理请求。
- ChatGPT GPT-6.1 Sol 的上游使用 Responses。双架构夹具预期同样命中平台门控且推理上游零请求。当前绑定准入只选原生匹配路由，该 Chat → Responses 组合属于协议合同不适用。平台准入具备后需单独验证协议拒绝。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/droid.json)
- `cli_local` 对照沿用前序脚本，在独立 Factory Home 配置原生 Chat 模型及回环服务，使用原版制品及正式网关。原生 ACP 直连的历史加载和模型续轮也由该脚本独立覆盖。两架构均待收集实际回执。 [前序 Linux 探针](../../../../../scripts/acp_skill_coexistence/droid_linux_acceptance.py)

## 统一回归入口

分别在两种 GNU Linux 原生主机上运行 `rustc -vV`，核对 host 后以 `droid --version` 和 `sha256sum` 确认制品。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向含正式安装目录的无凭据专用树。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_droid -- --ignored --exact --nocapture
```

每架构预期命中 1 项，覆盖两个独立选模场景。归档实际 OS、Rust host、源码版本、制品版本与摘要、退出码、命中数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。选模拒绝场景的实际请求协议和认证布尔值填不适用，推理请求数须为零。原生回环成功与获授权的真实账户成功分别留证。
