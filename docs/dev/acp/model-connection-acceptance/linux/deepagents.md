# DeepAgents · Linux 绑定模型连接

2026-12-02 静态记录。Cargo 检查、编译、单元测试、红绿灯、原生回环和真实账户验收均未执行，实际运行用例数为零。

| 原生 Rust host | 正式安装与发现 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | 固定 v5 npm 制品、x86_64 原生 Node，stdio ACP | 待验 |
| `aarch64-unknown-linux-gnu` | 固定 v5 npm 制品、aarch64 原生 Node，stdio ACP | 待验 |

两架构共用 `deepagents-acp@0.1.42` 的锁文件和安装合同。入口为 `config/acp-runtime/deepagents-0.1.42-model-source-v5/node_modules/.bin/deepagents-acp`，它指向包内 `dist/cli.js`，合同 SHA-256 为 `55aace3a7b5eb077e8cb6314465f6fb965d8ee844d134e7f361bbca6f5396d4c`。任务 17 提供正式 v5 安装与 `cli_local` 探针，以及独立私有目录中的 v6 候选探针。生产驱动仍缺双架构的受审 `session_model` 启动制品及正式网关中继、宿主文件与工具隔离回执。 [受管安装合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Linux 前序任务 17](../../mcp-acceptance/linux/deepagents.md)

旧 `stream_inner` 曾统一拒绝 ACP 绑定连接。共享提交 `5fe52fb082` 按受审平台与所选连接的协议重新判定准入。当前 DeepAgents 的正式 OpenAI 客户端显式关闭 Responses API，使用流式 `POST /v1/chat/completions`。共有绑定驱动要求文本、流式和工具能力，固定选定模型和工作区，只向子进程注入私有回环中继令牌。Linux 正式选模在解析模型协议前检查平台能力，双架构均预期返回 `UnsupportedCli`。 [旧拒绝的替代路径](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [DeepAgents 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/deepagents.rs)

- **API key**。Chat → Chat 符合协议，绑定夹具预期在选模阶段被平台门控拒绝，回环推理零请求。合法绑定的两轮回复、同一工具 ID 和结果的回放、取消及撤权后零新增请求均待正式 Linux 入口补验。
- **ChatGPT GPT-6.1 Sol**。当前绑定合同要求原生协议匹配，DeepAgents 的 Chat 客户端无法绑定 Responses 连接。夹具预期先命中平台拒绝，回环推理零请求。协议级拒绝回执待正式入口可用后单独采集。
- **原生本地配置**。前序 `cli_local` 探针以私有配置和合成凭据覆盖流式 Chat、同一模型的续轮历史、取消后续轮及重启恢复。工具审批、同一调用 ID 和结果回放由 v6 候选探针覆盖。两种探针的 Linux 原生结果与真实账户回执均待采集。 [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/deepagents.json) · [本地配置与候选探针](../../../../../scripts/acp_skill_coexistence/deepagents_linux_acceptance.py)

## 统一回归

2026-12-03 接续核对：前序提交 `681af0a854` 已交付正式 v5 冷安装、`cli_local` 会话和私有 v6 候选探针；不再将这些探针的实现列为缺口。当前 `deepagents::supports_session_view_target` 仍只允许 Darwin ARM64，Linux `validate_linux_session_model_target` 在入口核验和中继配置前拒绝，故 v5 安装或复制 v6 overlay 不能替代受审 `session_model` 入口。新增两项独立单测覆盖裸命令、v5 和 v6 显式入口携带选模参数时仍拒绝，以及 API key Chat 与 ChatGPT Responses 元数据均保持真实 Chat wire。已有双架构绑定夹具和生产门控断言保留。

可独立回归的分支是 v5 安装与 `cli_local`、API key/ChatGPT 选模拒绝及零推理、私有 v6 协议探针。正向绑定仍缺两种 GNU 架构的正式受审 v6 启动合同、入口/依赖身份核验与网关私有中继及宿主文件/工具隔离接线和回执，由前序 Linux 任务 17 提供，跨平台共有驱动接线归任务 136。已有候选不具备等价生产资格。本轮未运行 Cargo、测试或实机验收，新增单测留待统一回归；没有新增成功回执。

在两种 GNU 原生主机分别运行 `rustc -vV`，记录 OS、Rust host、源码版本、Node 与适配器版本。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的安装树，保留完整 v5 npm 安装和相对入口链接，在 `bin/node` 放对应架构的原生 Node。绑定用例每架构预期精确命中 1 项，运行 API key 和 ChatGPT 两个隔离场景。留存退出码、实际命中数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。选模拒绝时没有推理请求，请求协议和认证布尔值不适用。`cli_local` 和候选探针沿用任务 17 的统一回归命令，真实账户在已授权的私有环境单独留证。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_deepagents_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_deepagents -- --ignored --exact --nocapture
```
