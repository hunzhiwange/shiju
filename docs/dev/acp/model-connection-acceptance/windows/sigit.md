# siGit Code Windows 模型连接静态记录

| 原生 Rust host | 上游 1.7.10 原版 | 合约中的 EXE SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `sigit-win-amd64.exe`，PE Machine `0x8664` | `332057a6219dfdf2fdce1e515b80a1c75912ec34723b28e4816071e6aa751afc` |
| `aarch64-pc-windows-msvc` | `sigit-win-arm64.exe`，PE Machine `0xaa64` | `ec2452dc1eef001ed85f7ab0efb58db5cec52dfebcf261021e6d1715a56f92d1` |

两架构的合约均为 `pending`，正式发现不返回受审入口。Windows 深度接入任务 22 已记录原版缺少逐次工具审批、禁用宿主回调失败后的原生回退及禁用环境发现的补丁。正向连接依赖两个架构的受审构建、私有进程启动和隔离回执。当前生产关闭 `session_model` 和 `cli_local`，原版 EXE 仅供版本与摘要对照。 [前序记录](../../windows/sigit.md) · [制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/sigit.json)

旧版 `stream_inner` 统一拒绝 ACP 的绑定连接。共享提交 `5fe52fb082` 将其改为按平台驱动、所选模型能力与协议准入。siGit 驱动使用 Chat Completions，要求精确的 `--acp`、支持工具的模型和私有 HTTP 回环根地址。Windows 分派在写入配置前检查受审启动路径。通过启动校验后，`SIGIT_CONFIG_DIR` 的两级目录沿用私有 DACL 和重解析点检查，`OPENAI_BASE_URL` 指向回环中继的 `/v1`，子进程只取得会话中继令牌。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [siGit 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs)

| 独立分支 | 两架构的静态预期 |
| --- | --- |
| 原生供应商 API key，Chat → Chat | 网关建立并选中合成供应商连接后，正式会话选模因 `UnsupportedCli` 拒绝。预期上游推理请求为零。此用例独立于 ChatGPT 授权。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 生产网关在建立连接时拒绝 `chatgpt-token-sharing`，预期上游推理请求为零。任务 6 的登录门槛解除后，仍须先复核 siGit 的 Windows 来源门槛。受审来源就绪后，当前绑定准入要求原生协议匹配，Chat → Responses 预期在协议检查中拒绝。 |
| `cli_local` | 当前两架构均关闭该来源。受审启动和来源能力就绪后，使用独立 siGit 私有配置做原生对照。 |

## 统一回归

`acp_bound_windows_sigit` 已登记，双架构夹具分别声明选模和连接拒绝，省略受审运行时字段。当前共有解析器会先返回 `missing reviewed runtime metadata`。任务 136 需允许无制品的 Windows 夹具声明连接和选模拒绝，并继续要求聊天及正向用例提供受审制品。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/sigit.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

在两种原生 Windows 目标上分别执行。驱动单测预期命中 2 项，覆盖固定 Chat 协议、两种来源门控和已有私有目录检查。共有接线就绪后，集成过滤预期命中 1 项，执行两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_sigit_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_sigit -- --ignored --exact --nocapture
```

受审制品和隔离就绪后，先经正式聊天入口验供应商 API key 的流式 `POST /v1/chat/completions`。核对同一会话的两轮回复及同一工具调用 ID 的结果回放、取消关闭上游流、错误来源或撤权后零新增请求。ChatGPT 的真实授权与其他真实账户均在获授权的私有环境分别留证。

2026-12-02 仅核对源码、合约和夹具。红灯、绿灯、Cargo、单元测试、Windows 原生回环和真实账户验收均未执行，实际命中数为 0。实际 OS、Rust host、源码提交、原生制品版本与摘要复核、执行分支、退出码、请求协议及认证布尔值待采集。
