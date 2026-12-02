# iFlow Linux 绑定模型连接

2026-12-02 静态记录。Cargo 检查、编译、单元测试、红绿灯和 Linux 原生验收均未执行，实际运行用例数为 0。原生回环与真实账户回执分别待采集。

| 原生 Rust host | v4 合同要求的架构制品 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | x86_64 Node、`vendors/ripgrep/x64-linux/rg`、`@lydell/node-pty-linux-x64/pty.node` | 待验 |
| `aarch64-unknown-linux-gnu` | aarch64 Node、`vendors/ripgrep/arm64-linux/rg`、`@lydell/node-pty-linux-arm64/pty.node` | 待验 |

两种架构共用 `@iflow-ai/iflow-cli@0.5.19` 和修订 `iflow-0.5.19-model-source-v4`。发现入口为 `config/acp-runtime/iflow-0.5.19-model-source-v4/node_modules/.bin/iflow`。其目标 `bundle/entry.js` 的合同 SHA-256 为 `55710b7cfea2e5aefebfe0acec4eaf3e647d34538ee5835a3d724a49853d1fa6`。正式发现还校验固定 npm 锁、补丁后的 `bundle/iflow.js`、本架构 ripgrep 和 `pty.node`。任务 27 提供生产安装和隔离探针，两种架构均待实跑。 [Linux v4 制品清单](../../../../../patches/acp-model-source/iflow/linux-mcp-artifacts.json) · [正式制品核验](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/iflow.rs) · [Linux 前序任务 27](../../mcp-acceptance/linux/iflow.md)

注册入口固定 `--experimental-acp`。正式托管驱动追加 `--shiju-model-source`，要求模型具备 temperature 能力，将短期会话令牌和模型锁写入私有运行环境，并从带显式端口的 HTTP 数字回环生成 `IFLOW_baseUrl`，路径前缀为 `/v1`。请求使用流式 Chat Completions，工具执行需经过交互审批。生产启动时复核 v4 制品并限制传给 iFlow 的环境变量。 [驱动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/iflow.rs) · [Linux 启动隔离](../../../../../crates/libs/acp-client/src/client/process.rs)

旧版 `stream_inner` 统一拒绝 ACP 绑定连接。共享提交 `5fe52fb082` 将准入改为检查受审平台与连接合同。当前 Linux 显式托管路径能核验 v4 入口，公开 `session_model` 能力仍须取得两种架构的回执。正式选模先检查平台能力，再解析模型和协议。双架构夹具走正式网关，分别建立合成 API key 和回环 ChatGPT 授权，断言两个场景均在选模阶段返回 `UnsupportedCli` 且上游推理零请求。 [选模顺序](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [模型来源与协议](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/iflow.json)

- **API key 正向回归**。具备工具和 temperature 能力的 Chat → Chat 连接符合协议。公开绑定路径需取得两轮回复、原生只读 `glob` 的同一调用 ID 和结果在工具续请求及第二轮中的回放、取消时上游流关闭，以及撤权后拒绝且推理无新增请求。可用合成 `models.json` 作为工具目标。现行公开能力门控使这组断言待验。 [同 key 的 Chat 工具夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/iflow.json)
- **ChatGPT 协议合同**。GPT-6.1 Sol 的连接是 Responses，iFlow 的绑定客户端协议是 Chat。当前绑定准入只接受原生协议匹配。平台门控之后的协议级拒绝及零推理请求待单独验证。
- **原生本地配置对照**。前序探针在独立私有配置下用 iFlow 自有模型及授权运行 `cli_local`，覆盖流式多轮、隔离、取消和恢复。两种 GNU 架构上的结果及获授权真实账户的回执均待采集。 [本地配置和前序探针](../../mcp-acceptance/linux/iflow.md)

## 统一回归

在两种原生 GNU 主机分别运行 `rustc -vV`，记录 OS、glibc、Rust host、源码版本、Node 和 iFlow 版本。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的暂存树。保留完整 v4 安装、锁文件和相对 npm 入口链接，在暂存树的 `bin/node` 放入对应架构的原生 Node。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_iflow -- --ignored --exact --nocapture
```

红绿灯在对应源码版本使用同一入口。每种架构预期精确命中 1 项，含两个独立场景。记录实际退出码、命中数和脱敏的 `acp-bound-runtime`、`acp-bound-result`。选模拒绝的上游协议和认证布尔值不适用。在取得正向回执后记录实际协议、认证布尔值及已执行分支。
