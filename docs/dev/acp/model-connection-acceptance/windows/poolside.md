# Poolside Windows 模型连接静态记录

本轮只核对源码、合约和夹具。红灯、绿灯、Cargo、单元测试及 Windows 原生验收均未执行，实际测试命中 0 项。两架构的运行版本、退出码、推理协议、认证布尔值、回环成功和真实账户成功均待采集。

| 原生 Rust host | Poolside 1.0.16 候选归档内入口 | 合约中的 EXE SHA-256 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `pool-windows-amd64.exe` | `9ae5912a293958509bb17b37752db75cee96872045adc07a1b5ec5959be1b1cc` |
| `aarch64-pc-windows-msvc` | `pool-windows-arm64.exe` | `ab611bb50338e3b7bb0baa858025b6d220a97adb1e3ad3acdc5a935aae7d4368` |

两架构的生产合约均为 `pending`，因此无受审安装入口，`session_model` 与 `cli_local` 均关闭。当前 Windows 安装器支持 ZIP 和固定单文件 PE。两架构的 Poolside 原版候选均为 tar.gz，仍需受审的提取或导入路径，并保留用户同意。现有受审启动器依赖 Unix Docker socket 及 Seatbelt，Windows 尚缺等效的 Docker 与宿主隔离接线及 Poolside 的生产私有启动目录。正向路径依赖前序任务 16 补齐受管安装及隔离启动，复用私有 DACL、重解析点防护及受控进程管理。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/poolside.json) · [安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py) · [私有启动目录](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [前序安装与隔离记录](../../windows/poolside.md)

## 连接对照

旧版 `stream_inner` 统一拒绝 ACP 的绑定连接。共享提交 `5fe52fb082` 改为按受审来源与协议准入。正式会话选模先检查来源能力。Poolside 的协议分派为 Chat Completions，Windows 启动驱动在写入会话中继配置前拒绝未受审路径。 [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [启动驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/poolside.rs)

| 分支 | 静态预期 |
| --- | --- |
| 原生供应商 API key，Chat → Chat | 网关建立并选择回环供应商连接后，选模因 `UnsupportedCli` 拒绝，预期上游推理请求为零。此分支独立于 ChatGPT 授权。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前生产 Windows 网关在建立连接时返回 `unsupported model connection method`，预期上游推理请求为零。任务 6 的原生登录就绪后，仍需先复核 Windows 来源门槛。当前绑定准入只接受匹配的原生协议端点，因此 Chat → Responses 在该合同下不适用，实际协议拒绝仍待原生验证。 |
| `cli_local` | 当前生产合约关闭此来源。若前序任务交付受控启动并发布该来源，使用 Poolside 自有私有配置独立回归。 |

双架构夹具各定义两个拒绝场景。Windows 单测在协议层断言 Chat 原生端点和 Bearer 认证可选，Responses 上游因当前绑定规则没有可用转换而拒绝。安装发现、两种来源的正式启动门槛，以及驱动在写入中继配置前的拒绝另有断言。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/poolside.json) · [Windows 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/poolside_windows_tests.rs) · [ChatGPT 本机授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

任务 136 的提交 `20f8c0ed88` 已接通无制品条目的连接和选模拒绝路径。两架构的拒绝用例无需设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 或暂存候选 EXE。该提交的受保护 DACL 用于将来有受审制品的测试暂存。Poolside 生产启动仍需自己的私有目录及隔离入口。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共用解析与暂存](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两台原生 Windows 主机分别核对 Rust host。前序探针可独立核对原版候选的版本和摘要。每架构定向集成入口预期命中 1 项并执行 2 个独立拒绝分支，驱动单测预期命中 3 项。记录实际源码版本、host、有效测试数、命令、退出码及脱敏的 `acp-bound-result` 和 `acp-bound-runtime`。若上游请求为零，实际推理协议及认证记为不适用。 [候选探针](../../windows/poolside.md#待回归)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_poolside_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_poolside -- --ignored --exact --nocapture
```

受审安装与隔离启动交付后，经正式聊天入口先验供应商 API key 的流式 `POST /v1/chat/completions`，核对同一会话两轮、同一工具调用 ID 的结果回放、取消及撤权后零新增请求。真实获授权账户与回环分别留存脱敏回执。
