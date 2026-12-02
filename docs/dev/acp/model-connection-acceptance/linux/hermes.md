# Hermes Agent Linux 模型连接静态记录

源码基线为 `146693a3a4`。本轮实际运行 0 项。Cargo 检查、编译、单元测试、红绿灯、原生回环和账户验收待统一回归。

| 原生 Rust host | 前序任务 26 的安装合约 | 待取证 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Hermes 0.19.0 v4，原生 x86_64 Python 3.12，以 `bin/hermes acp` 启动 | 安装、版本和解释器摘要、选模拒绝、私有 HOME 下的 `cli_local` 对照 |
| `aarch64-unknown-linux-gnu` | Hermes 0.19.0 v4，原生 aarch64 Python 3.12，以 `bin/hermes acp` 启动 | 独立采集 ARM64 安装、版本和解释器摘要、选模拒绝、私有 HOME 下的 `cli_local` 对照 |

两架构共用仓库启动脚本文本，合同 SHA-256 为 `d8a09cfd756cc23f8b7d560fa7b54e74ba8aa52d109fa1cdbfc8a8f8c11cc1f9`。注册表还核对解释器 ELF、wheel 版本及补丁后的文件摘要。前序任务已接入官方安装和本机发现，Linux 归类为 `ReviewedLocal`。从正式安装后的目录准备夹具，使用 `installed` 发现并对照同一绝对入口。 [Linux 清单](../../../../../patches/acp-model-source/hermes/linux.json) · [注册表实现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/hermes.rs) · [前序验收](../../mcp-acceptance/linux/hermes.md)

## 连接与审批边界

共享提交 `5fe52fb082` 用按平台与协议判断的准入替换旧 `stream_inner` 里对已绑定连接的统一拒绝。Hermes 的驱动使用 Chat，私有配置指向回环 `/v1/chat/completions`，并为主模型、辅助任务和委派配置会话中继令牌。Linux 未注册受审客户端模型驱动，当前选模在解析绑定模型和创建中继前返回 `UnsupportedCli`。现有受限 Hermes 启动器只支持 Darwin arm64。保留 Linux 门控，待两架构证明工作区、终端和网络隔离，以及按会话、工具和原调用 ID 消费的一次性 MCP 批准。 [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Hermes 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/hermes.rs) · [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [受限启动器](../../../../../crates/libs/acp-client/src/client/hermes_sandbox.rs)

- API key 的 Chat → Chat 在协议上匹配。双架构夹具预期选模拒绝和上游零推理请求。Linux 隔离条件满足后，从正式聊天入口补验两轮、同 ID 工具结果回放、取消及撤权后零新增请求。
- 合成 ChatGPT GPT-6.1 Sol 的上游使用 Responses。双架构夹具预期先命中 Linux 选模门控，推理上游零请求。当前绑定合同不提供该组合的 Chat → Responses 转换。平台具备准入条件后，应单独验证协议拒绝和零推理请求。 [绑定协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/hermes.json)
- `cli_local` 对照沿用前序验收，在私有 HOME 配置 Hermes 原生 Chat 模型与回环服务，原生工具使用现有全访问审批。受限启动和托管挂载保持现有拒绝。直接 ACP 探针的工具结果回放属于独立对照，网关批准和撤权仍需通过生产入口取证。 [前序验收探针](../../../../../scripts/acp_skill_coexistence/hermes_linux_acceptance.py)

## 统一回归入口

分别在两种 GNU Linux 原生主机上以 `rustc -vV` 核对 host，并记录 `hermes acp --version` 的输出、退出码及启动器和解释器的实测摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据安装树，按夹具路径保留正式 v4 目录和补丁文件。共用入口复制 `config/acp-runtime` 时要求符号链接为相对路径且目标留在源运行时树内。若安装生成外部或绝对的 Python 链接，需先在专用回归树中摆放同架构解释器及所需基础运行时，并核对复制后的入口和 Python 版本。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_hermes_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_hermes -- --ignored --exact --nocapture
```

单元测试每架构预计命中 2 项，核对 Chat 协议和现有能力门控。集成入口每架构预计命中 1 项，覆盖两个独立选模拒绝场景。记录实际 OS、Rust host、源码版本、制品版本和摘要、退出码、命中数及脱敏回执。选模拒绝分支的实际请求协议与认证布尔值填不适用，回执须确认推理请求数为零。正向回环和获授权真实账户的请求协议、认证布尔值与结果分别留证。
