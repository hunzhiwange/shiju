# Goose Linux 模型连接静态记录

| 原生 Rust host | 正式安装目录（位于 `config/acp-runtime`） | `goose` SHA-256 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `goose-v1.57.0-linux-x86_64-native` | `28fdc727834cf9df430c4ed8325897afe41a0efaa7cd7f6c2ed13d75a0296dee` | 待验 |
| `aarch64-unknown-linux-gnu` | `goose-v1.57.0-linux-aarch64-native` | `9f595d283227a1196333655c7012ec5f7daf5fead63150545b377baf74da0edb` | 待验 |

正式安装仅提供上游 Goose v1.57.0 的 `cli_local` 入口 `goose acp`。发现与启动校验文件归属、权限、ELF 架构和固定摘要。Linux 补丁仍以候选方式构建，正式注册表没有受审补丁制品的发现入口。两种架构均缺该制品经正式网关连接私有中继的证据，以及会话 Skill、MCP 和审批隔离证据。 [固定制品清单](../../../../../patches/acp-model-source/goose/linux-artifacts.json) · [正式安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/goose.rs) · [前序任务 23 验收](../../mcp-acceptance/linux/goose.md)

旧流入口曾统一拒绝 ACP 绑定连接。共享提交 `5fe52fb082` 改为核对受审启动能力和所选模型的协议合同。当前 Goose 在 Linux 的选模入口先按 `UnsupportedCli` 拒绝 `session_model`。Goose 客户端的 OpenAI 路由使用流式 `POST /v1/chat/completions`。共有受管驱动要求固定参数、模型锁、独立配置目录和会话专属回环令牌。 [选模实现](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Goose 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/goose.rs)

- **API key**。Chat → Chat 符合协议。双架构夹具预期在正式网关选模阶段被平台门控拒绝，回环推理请求数为零。
- **ChatGPT GPT-6.1 Sol**。当前合同不支持 Goose 的 Chat 客户端选择 Responses 型连接。双架构夹具预期先命中同一平台门控，回环推理请求数为零。待受管入口具备后，再采集协议级拒绝回执。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/goose.json)
- **原生本地配置**。独立 `cli_local` 探针以私有 Goose 配置和合成凭据走真实网关，检查模型、Chat 请求认证、两轮历史、取消及网关重启恢复。选中 Skill 与 MCP 的拒绝对照检查零推理和零工具执行。补丁候选的工具批准、调用 ID 与结果回放属于独立 ACP 探针。两架构的正式回环与真实账户结果均待验。 [Linux 回环探针](../../../../../scripts/acp_skill_coexistence/goose_linux_acceptance.py)

## 统一回归

在两种 GNU 原生主机分别执行 `rustc -vV`，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据安装树。使用表内制品，保留所有者执行权限，目录和可执行文件禁止组或其他用户写入。每架构预期精确命中一个用例，覆盖两种绑定拒绝。CLI 本地来源对照沿用前序任务 23 的 Linux 探针。补丁制品具备正式受审入口后，通过聊天入口补验两轮真实回复、获批工具及同一 ID 的结果回放、取消和撤权后零新增推理请求，并在已获授权的私有环境采集账户回执。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_goose_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_goose -- --ignored --exact --nocapture
```

本轮只核对源码、清单与夹具，Cargo、红灯、绿灯、单元测试和实机均未执行，实际运行用例数为零。待按架构记录实际 OS、Rust host、源码版本、适配器版本与摘要、命令退出码、命中数、请求协议、认证布尔值及分支结果。
