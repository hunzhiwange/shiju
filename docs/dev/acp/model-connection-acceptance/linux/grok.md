# Grok Build Linux 模型连接静态记录

源码基线 `576f32c92e`。前序 Linux 任务固定 Grok Build `1.0.77 (50ca579fa996)`，使用原生 `bin/grok agent stdio`。注册表按 GNU 架构选择制品，安装核对 npm 归档完整性、ELF 架构和原生入口摘要，发现时复核所有者、权限及摘要。下表为清单预期值。 [Linux 安装合同](../../../../../patches/acp-model-source/grok/linux-artifacts.json) · [前序 Linux 验收](../../mcp-acceptance/linux/grok.md)

| 原生 Rust host | 安装目录 | 原生入口 SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `grok-1.0.77-model-source-v1` | `b702950aa5827d855e493278ab6215a4e0f5bceb5bba6c6243a9f55cdd143b0a` |
| `aarch64-unknown-linux-gnu` | `grok-1.0.77-model-source-v1` | `b30eee14a656124ef3c9da8577b5e783ef2cffabeb2b679c5c49633e77eed574` |

共享提交 `5fe52fb082` 将旧 `stream_inner` 的统一拒绝改为按平台能力和所选连接协议校验。当前 Linux 正式入口仅公布 `cli_local`。Grok 缺少已注册的 Linux 受管启动驱动，候选投影缺少双架构的正式网关隔离与续轮回执。共享 Grok 驱动的投影合同使用私有 `GROK_HOME`、会话中继令牌和 Chat Completions。网关管理的 xAI OAuth 仍限于 HTTPS `api.x.ai:443` 的两个允许推理路径。 [选模校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Grok 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/grok.rs) · [xAI OAuth 边界](../../../../../crates/libs/model-transport/src/xai_oauth_transport.rs)

- **API key，Chat → Chat**。双架构夹具使用合成连接、受审入口和正式网关，预期在选模阶段返回 `UnsupportedCli`，回环推理上游零请求。待 Linux 受管隔离验证后，再测两轮回复、工具调用 ID 与结果回放、取消及撤权后零新增请求。
- **ChatGPT，Chat → Responses**。合成 GPT-6.1 Sol 连接预期先在选模阶段受相同平台门控拒绝，回环推理上游零请求。当前 Linux 用例无法进入后续协议判定。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/grok.json)
- **`cli_local` 与真实账户**。前序原生探针使用独立 `GROK_HOME` 和回环 Chat 服务，覆盖正式网关选择自有模型、全访问授权、续轮、会话隔离、取消及恢复。候选投影的工具审批与调用 ID 另有探针。两项均待原生回归。真实 xAI 账号、真实 ChatGPT 账号与付费推理须分别取得授权后留独立回执。 [原生探针](../../../../../scripts/acp_skill_coexistence/grok_linux_acceptance.py)

## 统一回归

本轮未执行 Cargo、单元测试、双架构红绿灯、回环或真实账户验收。实际执行用例数为 0，退出码和请求回执待取证。两种 GNU 主机分别用 `rustc -vV` 核对原生宿主，用 `grok --version` 和 `sha256sum` 核对制品。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据安装树，按夹具在 `config/acp-runtime` 下保留固定入口。每架构单元测试预计命中 2 项，端到端预计命中 1 项并执行 2 个独立拒绝场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_grok_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_grok -- --ignored --exact --nocapture
```

记录实际 OS、Rust host、源码版本、制品版本和摘要、退出码和命中数。两个拒绝场景应分别输出 `phase=selection rejected=true inference_requests=0`，请求协议和认证布尔值对未发生的请求不适用。正向回环及真实账户另记实际协议、脱敏认证布尔值和已执行分支。
