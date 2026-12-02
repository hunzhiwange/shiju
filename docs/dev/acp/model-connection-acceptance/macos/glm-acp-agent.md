# GLM Agent macOS 模型连接静态记录

本轮编写回归用例，实际执行 0 项。Cargo 检查、编译、红灯、绿灯、原生进程和真实账户验收均待统一回归。以下协议、启动条件和拒绝结果来自源码和夹具，真实主机、退出码及脱敏认证布尔值待采集。

| 原生目标 | 当前受管启动条件 | 待取得的回执 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 GLM 1.17.1 v3 安装、绝对路径 Node.js、空适配器参数。已有 v3 历史共存回执。 | 正式绑定连接的 Chat 回环、取消和撤权，ChatGPT 选模拒绝，以及独立的 CLI 本地来源对照。 |
| `x86_64-apple-darwin` | 同一 npm 入口和摘要合同。安装器和 GLM 模型来源分支允许该目标，仍须通过受审安装和 Node.js 门控。 | Intel 原生 Node.js、独立安装和绑定连接回执，包括 ChatGPT 选模拒绝及 CLI 本地来源对照。 |

固定入口为 `config/acp-runtime/glm-acp-agent-1.17.1-model-source-v3/node_modules/glm-acp-agent/dist/index.js`，SHA-256 为 `d0d9237bffcbd5017a0085aa3c4625c29e2b750f87c358fa9c455d3cd4cdbd98`。注册表发现还校验受管合同所列的补丁文件。正式客户端通过 Node.js 启动该 JS 入口，并移除 `NODE_OPTIONS` 和 `NODE_PATH`。POSIX 驱动要求绑定状态目录归有效用户所有、权限为 `0700`，并拒绝符号链接。GLM 子进程的 `Z_AI_API_KEY` 来自会话中继，`ACP_GLM_BASE_URL` 指向私有回环的 `/v1`。 [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/glm_acp_agent.rs) · [历史 v3 回执](../../skill-coexistence/glm-acp-agent.md)

旧 `stream_inner` 统一拒绝 ACP 使用绑定连接。共享提交 `5fe52fb082` 将准入改为按受审驱动、模型工具能力和连接授权的端点协议判断。GLM 的原生协议为 Chat Completions。静态核对沿用当前准入与平台门控。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台门控与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

- **Chat API key**。夹具使用正式网关和真实适配器，以回环替换供应商。预期四次 `/v1/chat/completions` 流式请求通过模型及认证检查。首轮读取隔离测试目录内的合成 `models.json`，核对同一工具 ID 和结果正文。第二轮复核工具结果和首轮回复仍在历史中。最后取消一个悬挂请求并核对上游关闭，撤权后重发预期拒绝且上游不新增推理请求。
- **ChatGPT**。夹具的 GPT-6.1 Sol 绑定端点为 Responses。当前共享准入未为绑定连接传入跨协议转换，预期选择阶段返回协议不匹配，上游推理请求数为零。ChatGPT 账号和真实账户回执另行采集。
- **CLI 本地来源**。能力表保留 `cli_local`。用独立 HOME、已授权的 GLM 原生配置和受审入口完成本地来源对照。确认它沿用自己的配置和认证，记录实际模型和请求协议的脱敏结果。

## 统一回归

两种架构各用 `rustc -vV` 核对原生宿主。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的专用安装树，准备合同对应的完整受管 v3 目录和同架构的 `bin/node`。入口使用已有测试登记，预期每台宿主命中 1 个集成用例，含两个隔离的连接场景。驱动单测预期每种架构命中 2 项。 [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/glm-acp-agent.json) · [驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/glm_acp_agent_tests.rs)

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_glm_
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_glm_acp_agent -- --ignored --exact --nocapture
```

分别留存源码版本、实际 Rust host、适配器和 Node.js 版本、制品摘要、退出码及测试数。回环保存脱敏的 `acp-bound-runtime` 和 `acp-bound-result`，真实账户仅在已获授权的私有环境取证。
