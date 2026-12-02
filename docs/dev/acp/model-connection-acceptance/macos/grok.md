# Grok Build macOS 模型连接静态记录

静态核对以 `85a2b7827c` 为源码基线。绑定连接红灯、绿灯、Cargo 检查、编译、单测和两种架构的原生验收均留待统一回归。本轮实际执行用例数为 0，无实测退出码、请求或认证回执。

| 原生目标 | 制品与门控 | 待验 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 历史共存回执使用 Grok Build `1.0.77 (50ca579fa996)`，入口为 `grok agent stdio`，SHA-256 为 `197c66a63e5ac46e07450b0ca21d141ce665050a412180f185dadfae1c7a5b2a`。夹具通过隔离 PATH 从 `bin/grok` 发现同一原生制品。 | 以当前网关运行已授权 Chat 连接、ChatGPT 拒绝以及独立 `cli_local` 对照。 |
| `x86_64-apple-darwin` | `session_model` 仍受 Darwin arm64 门控。仓库当前缺少 Intel 的受审摘要及原生回执，`cli_local` 有独立能力入口。 | 运行 Intel 门控单测及本机来源对照。绑定启动闭环等待 Intel 受审制品和原生回执。 |

共享选模修复已将旧的 ACP 绑定连接统一拦截改为按当前驱动和已选模型的连接合同判定。静态红灯路径位于启动阶段。Grok 进入绑定启动校验时没有通用安装合同，因 `ACP connection requires a reviewed executable contract` 被拒绝。本次将已有 Darwin arm64 审查摘要接入绑定启动校验，要求绝对路径、可执行普通文件及摘要一致。相对路径的 `npx` 回退、同名替换制品和 Intel 均应被拒绝。原有驱动继续使用私有 `GROK_HOME`、绑定模型 TOML 和仅限会话的中继令牌，原生 xAI 路由沿用原合同。 [历史回执](../../skill-coexistence/grok.md) · [启动校验](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/grok.rs)

- **Chat API key**。夹具通过正式网关选用合成连接。预期总计四次 Chat Completions 流式请求，依次触发只读 `read_file`、核对同一调用 ID 和合成文件内容、检查第二轮仍携带该工具结果、挂起第三轮并验证上游关闭。撤权后应拒绝重发，推理请求数保持不变。首轮文件读取的路径解析、审批及取消行为待原生核对。
- **ChatGPT**。GPT-6.1 Sol 对照使用 Responses 上游；当前绑定选模以 Grok 驱动的 Chat 原生协议判定。预期在选模阶段明确拒绝且推理上游零请求。合同依据来自当前准入规则，实际拒绝仍待回归。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [回归夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/grok.json)
- **真实账户与本机来源**。合成 Chat 夹具覆盖正式连接与中继，不访问 xAI 或 ChatGPT 账户。真实 xAI 连接及 Grok 自有 `cli_local` 需使用独立的获授权配置验证，分别记录脱敏回执。

## 统一回归

两种架构先用 `rustc -vV` 核对原生宿主，再运行第一条命令，预期各命中 2 项。Apple 芯片另核对 `grok --version` 和摘要，将同摘要原生入口放在无凭据安装树的 `bin/grok`，设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 后运行第二条命令，预期命中 1 项，包含两个独立场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_grok_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_grok -- --ignored --exact --nocapture
```

保存实际源码版本、宿主、制品版本和摘要、退出码与命中数。回环另保存 `acp-bound-result`、`acp-bound-runtime` 和脱敏认证布尔值。
