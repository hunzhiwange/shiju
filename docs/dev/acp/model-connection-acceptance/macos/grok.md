# Grok Build macOS 模型连接

Darwin arm64 的受管 Grok Build 使用原生 Chat 协议。仅已绑定的官方 OpenAI Token Sharing 连接可以使用流式 Chat → Responses 中继。绑定启动校验使用受审制品摘要，Intel 仍受平台门控。

| 原生目标 | 制品与门控 | 待验 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 历史共存回执使用 Grok Build `1.0.77 (50ca579fa996)`，入口为 `grok agent stdio`，SHA-256 为 `197c66a63e5ac46e07450b0ca21d141ce665050a412180f185dadfae1c7a5b2a`。夹具通过隔离 PATH 从 `bin/grok` 发现同一原生制品。 | 完成 Chat API key 原生回环和独立 `cli_local` 对照。 |
| `x86_64-apple-darwin` | `session_model` 受 Darwin arm64 门控。无制品夹具覆盖 API key 和 ChatGPT 的选模拒绝。`cli_local` 有独立能力入口。 | 运行 Intel 门控单测、网关拒绝用例及本机来源对照。绑定启动闭环仍缺 Intel 受审制品及原生回执。 |

共享选模修复已将旧的 ACP 绑定连接统一拦截改为按当前驱动和已选模型的连接合同判定。静态红灯路径位于启动阶段。Grok 进入绑定启动校验时没有通用安装合同，因 `ACP connection requires a reviewed executable contract` 被拒绝。本次将已有 Darwin arm64 审查摘要接入绑定启动校验，要求绝对路径、可执行普通文件及摘要一致。相对路径的 `npx` 回退、同名替换制品和 Intel 均应被拒绝。原有驱动继续使用私有 `GROK_HOME`、绑定模型 TOML 和仅限会话的中继令牌，原生 xAI 路由沿用原合同。 [历史回执](../../skill-coexistence/grok.md) · [启动校验](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/grok.rs)

- **Chat API key**。夹具通过正式网关选用合成连接。预期总计四次 Chat Completions 流式请求，依次触发只读 `read_file`、核对同一调用 ID 和合成文件内容、检查第二轮仍携带该工具结果、挂起第三轮并验证上游关闭。撤权后应拒绝重发，推理请求数保持不变。2026-12-07 原生夹具在首轮因未预期的上游请求退出 101，文件读取、审批及取消行为待回归。
- **ChatGPT**。具备所需工具能力的官方订阅模型走 Chat → Responses 中继。中继核对历史中的模型标识和当前会话绑定，转换模型支持的推理强度，并按订阅端的采样规则处理标题请求。独立负向用例确认缺少工具能力时在选模阶段拒绝，上游为零请求。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [回归夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/grok.json)
- **Intel 选模**。网关的 `PUT /session/{session_id}/acp-model-source` 在模型解析、协议校验与启动准备前检查 `session_model` 的平台能力。合成 Chat API key 和 ChatGPT 连接均预期返回 `UnsupportedCli` 的公开提示。共有夹具将断言两个场景的选模拒绝和推理上游零请求。 [网关选模路由](../../../../../crates/libs/gateway-session/src/acp_options.rs) · [来源能力校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs)
- **真实账户与本机来源**。2026-12-07 官方订阅原会话完成编辑器写入，8 次 OpenAI HTTP 200。 [订阅回执](../../ACP验收.md#grok-build-回执openai-订阅)
- **其他来源**。合成 Chat 夹具使用回环上游。真实 xAI 连接及 Grok 自有 `cli_local` 需使用独立的获授权配置验证，分别记录脱敏回执。

## 统一回归

两种架构先用 `rustc -vV` 核对原生宿主。第一条命令预期各命中 2 项，第二条命令预期各命中 1 项，各包含两个隔离场景。Apple 芯片另核对 `grok --version` 和摘要，将同摘要原生入口放在无凭据安装树的 `bin/grok`，设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。Intel 的拒绝用例可在无 Grok 制品的隔离环境中运行。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_grok_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_grok -- --ignored --exact --nocapture
```

保存实际源码版本、宿主、退出码与命中数。回环另保存 `acp-bound-result` 与 `acp-bound-runtime`，有制品或推理请求的场景分别保存制品版本与摘要、脱敏认证布尔值。
