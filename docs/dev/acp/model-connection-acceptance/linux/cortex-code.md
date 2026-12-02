# Cortex Code Linux 模型连接静态记录

前序任务 14 的安装入口固定 Snowflake 版本 `1.2.46+175654.6f8561fd271f`。注册表核对 GNU 架构、归档和原生入口摘要，发现时复核所有者、目录和文件权限，并以 `cortex acp serve` 启动 `cli_local`。原版 `--model` 覆盖会话模型，原生账号流程使用私有 HOME 中已配置的 Snowflake 连接。 [Linux 制品清单](../../../../../patches/acp-model-source/cortex-code/linux-artifacts.json) · [注册表](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/cortex_code.rs) · [官方 ACP 合同](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp)

| 原生 Rust host | 固定安装目录名 | 清单中的原生 `cortex` SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `cortex-code-1.2.46+175654.6f8561fd271f-linux-x86_64-native` | `42cbc28b4ceef8e8c4e897e0db447b6d47cb32a625b5434830de4b23824e4313` |
| `aarch64-unknown-linux-gnu` | `cortex-code-1.2.46+175654.6f8561fd271f-linux-aarch64-native` | `a894b18f42af7b4d0f74f0d790b0850fca4bd9902f38ae9020008297a706bb41` |

## 绑定连接与协议

共享提交 `5fe52fb082` 用平台能力与绑定连接协议校验替代旧 `stream_inner` 的统一拒绝。Cortex 私有 Provider 候选可固定模型别名，向私有回环 `/v1/chat/completions` 发起 Chat 请求。驱动核对启动参数和受审入口后才写入会话中继令牌。双架构候选 ELF 有固定摘要，现有启动器与 MCP 桥依赖 Darwin Seatbelt。Linux 注册表只安装原生账号入口，模型来源分派缺少经验证的 Linux Provider 启动与隔离，正式绑定路径在选模阶段返回 `UnsupportedCli`。 [选模检查](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Cortex 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/cortex.rs) · [Provider 补丁](../../../../../patches/acp-model-source/cortex-code/apply.py) · [隔离启动器](../../../../../patches/acp-model-source/cortex-code/launcher.py)

- API key 的 Chat → Chat 协议匹配。独立夹具预期网关在模型来源选模阶段拒绝，回环上游收到零推理请求。两轮回复、相同工具调用 ID 和结果回放、取消及撤权后零新增请求需在 Linux Provider 隔离通过后补验。
- 合成 ChatGPT GPT-6.1 Sol 连接的上游为 Responses。网关先检查平台能力，再验证绑定模型协议。双架构夹具预期当前先按平台拒绝，回环上游收到零推理请求。受审隔离补齐后需复验 Chat 与 Responses 的原生协议限制。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/cortex-code.json) · [绑定协议选择](../../../../../crates/libs/llm-runtime/src/prompt.rs)
- `cli_local` 使用原版账号配置。前序探针通过私有 HOME 核对安装、握手及挂载拒绝，执行结果待回归。独立记录获授权 Snowflake 账号下的模型选择、两轮回复、工具结果回放和取消。 [前序 Linux 验收计划](../../mcp-acceptance/linux/cortex-code.md)

## 统一回归

本轮未执行 Cargo、单元测试、原生红绿灯、回环或真实账户验收，实际测试数为 0。分别在两种 GNU 主机通过 `rustc -vV` 核对 Rust host，再用原生 `cortex --version` 核对运行版本。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向对应的无凭据暂存根，按夹具的 `config/acp-runtime` 路径保留正式安装入口及 `0700` 权限。共用入口复制目录时使用 `umask 077`，使复制后的运行时目录满足注册表的 `0700` 校验。每架构端到端预计命中 1 项和 2 个拒绝场景，定向单元测试预计命中 3 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_cortex_code_
(
  umask 077
  python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_cortex_code -- --ignored --exact --nocapture
)
```

归档实际 OS、Rust host、制品版本及摘要、源码版本、退出码、命中数和脱敏回执。选模拒绝分支的请求协议与认证布尔值不适用，回执应确认零推理请求。正向回环和真实账号的协议、认证布尔值与实际执行分支待各自取证。
