# Qoder CLI · Linux 模型连接静态记录

2026-12-02，本轮仅核对源码、固定制品清单及官方 CLI 合同。Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收均未执行，实际执行用例数为 0。

两个 GNU 架构通过正式安装入口使用 `@qoder-ai/qodercli@1.1.88`，修订为 `qoder-1.1.88-model-source-v3`。正式发现入口为该修订下的 `node_modules/@qoder-ai/qodercli/bundle/qodercli.js`，以 `--acp` 启动。两个架构的 bundle 清单 SHA-256 均为 `c84bebad4470481f7c34327f1d5ed42d9af741abafe2cbf62c7b9bc5a2b7de7e`。注册表复核固定包与对应 ELF helper。下表是清单预期，两个宿主的版本、摘要及隔离均待原生验证。 [固定制品清单](../../../../../patches/acp-model-source/qoder/linux.json) · [安装和发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/qoder.rs) · [前序 Linux 验收](../../mcp-acceptance/linux/qoder.md)

| 原生 Rust host | 固定 helper |
| --- | --- |
| `x86_64-unknown-linux-gnu` | `@qoder-ai/qodercli-ripgrep-linux-x64@1.1.88` |
| `aarch64-unknown-linux-gnu` | `@qoder-ai/qodercli-ripgrep-linux-arm64@1.1.88` |

## 连接分支

旧 `stream_inner` 对带模型连接的 ACP 请求统一拒绝。当前选模先查 `SessionModel` 来源能力，再查模型和线协议。Qoder 的 Linux v3 私有候选使用 OpenAI Chat Completions SSE，生产 `source_protocol` 同样声明 Chat。两个 Linux 架构目前只发布 `cli_local`，Linux 驱动表尚未接入 Qoder 的 `session_model`。固定制品的安装和发现独立于该能力门控。夹具验证现有拒绝及零上游请求，期待值尚无运行回执。 [选模校验](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动门控与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/qoder.json)

| 场景 | 当前静态预期 |
| --- | --- |
| 支持工具的 Chat API key | 协议匹配，当前在选模阶段按 `UnsupportedCli` 拒绝，预期零上游推理请求。正式绑定的两轮回复、同一工具 ID 与结果回放、取消和连接撤权待验。 |
| ChatGPT GPT-6.1 Sol | 当前同样先按 `UnsupportedCli` 拒绝，预期零上游推理请求。按现有绑定合同，选模要求直接匹配，Chat 到 Responses 的转换不在 Qoder 的绑定路由内；协议阶段的实际拒绝待平台准入后验证。 |
| Qoder `cli_local` | 复用 CLI 登录状态及账户模型权益。官方 BYOK 面向 Individual 计划，通过 `/model` 的 Custom 向导配置，账户目录决定模型、供应商及凭据字段，官方合同排除手写 `settings.json` 配置 BYOK。需用获授权账号和独立配置从正式聊天入口核对模型、续轮、工具回放和取消；原生工具的当前全访问授权与撤销另验。 |

仓库的私有候选走回环模型、私有配置及合成中继令牌。原生探针覆盖续轮、工具调用 ID、取消、恢复与隔离，候选覆盖范围独立于生产绑定及真实账户回执。发布受管能力前仍需在两个原生宿主验证会话审批、撤销与恢复、原生副作用隔离，以及 MCP 的进程、网络和凭据隔离。 [Qoder CLI 自定义模型](https://docs.qoder.com/cli/custom-models) · [Qoder ACP 登录](https://docs.qoder.com/cli/acp#login-and-usage) · [Qoder 私有配置驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qoder.rs) · [Linux 候选探针](../../../../../scripts/acp_skill_coexistence/qoder_linux_acceptance.py)

## 统一回归

在两个非 root GNU 原生宿主分别用 `rustc -vV` 核对架构，按前序 Linux 探针安装对应制品。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向含完整 v3 运行时树的专用无凭据目录，并在隔离 PATH 提供原生 Node。分别运行定向命令，预期每个宿主命中 3 项驱动单测和 1 项端到端用例。 [原生安装与回环入口](../../mcp-acceptance/linux/qoder.md)

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_qoder_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_qoder -- --ignored --exact --nocapture
```

按架构归档实际 OS、Rust host、CLI、Node 与制品摘要、源码版本、命令、退出码、有效用例数及脱敏的 `acp-bound-runtime`、`acp-bound-result`。记录实际执行分支。零推理请求时，请求协议和认证布尔值不适用。候选回环、正式绑定和真实账户各自记录实际协议、脱敏认证布尔值与结果。
