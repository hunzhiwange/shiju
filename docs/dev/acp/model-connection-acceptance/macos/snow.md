# Snow macOS 模型连接静态记录

Apple 芯片制品静态核对的源码基线为 `63f063d353`。Intel 选模拒绝夹具采用 `20f8c0ed88` 的共有验收入口。本轮执行测试 0 项，Cargo、红绿灯、原生和真实账户验收均留待统一回归。

| 原生目标 | 制品与现有门控 | 待验分支 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审包为 `snow-ai@0.9.14` v4，经 Node 启动 `bundle/cli.mjs --acp`。缓存入口 SHA-256 为 `b3fb29de76fe1e89ab229b0954bca728589948940e2f203d0ca7ab56ea8702dd`，与当前制品合同一致。 | 正式选模及网关回环中的 API key Chat、ChatGPT Responses 和 Chat 启动拒绝。 |
| `x86_64-apple-darwin` | 当前门控只发布 `cli_local`。`session_model` 在选模阶段受平台门控拒绝，负向回环无需 Snow 制品。 | 运行 Intel 门控单测及网关 API key Chat、ChatGPT Responses 拒绝用例。原生 `cli_local` 对照仍需 Intel Node、可核验的 Snow 制品和隔离配置。 |

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [历史 v4 记录](../../skill-coexistence/snow.md)

旧绑定选模路径曾统一拒绝绑定连接。当前共享入口按来源与模型协议准入，并在 macOS 启动时验证受审入口。Snow 的本次修复将启动配置所用的适配器名和端点归一化与协议选择对齐，覆盖带两侧空白的 Chat 和 Responses。驱动通过私有 `SNOW_CONFIG_DIR/config.json` 注入会话中继令牌和选中的模型别名，Chat 发往 `/v1/chat/completions`，Responses 发往 `/v1/responses`。历史 Darwin ARM64 四协议原生探针与回环记录早于本任务，当前 ChatGPT OAuth 绑定回环和真实账户请求均待验。 [选模](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/snow.rs) · [历史协议观察](../../../../shiju/acp-model-source/evidence/snow/native-protocols.json)

回环夹具的两个正向分支均用只读的 `subagent-agent_session_query` 查询隔离会话中空的子任务记录，无需启动子代理。夹具断言工具调用 ID 及结果在首轮追加请求和下一轮中均能回放，另覆盖取消、连接撤销及撤销后的零新增推理。原生 Chat 固定携带 temperature，负向分支选取无 temperature 能力的模型，预期启动拒绝且上游零推理。ChatGPT 分支由回环 OAuth 建立账号绑定，选择 `gpt-6.1-sol` 并使用 Snow 的原生 Responses。 [回环夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/snow.json)

Intel 的两个分支先通过回环建立并选中连接，再请求 `PUT /session/{session_id}/acp-model-source`。生产网关在解析供应商模型和准备启动前检查来源能力，并将 `UnsupportedCli` 映射为 HTTP 400。夹具断言对应的拒绝文案和上游零推理请求。候选协议沿用 Apple 芯片场景的 Chat 和 Responses，Intel 上实际请求协议与认证布尔值不适用。 [网关路由](../../../../../crates/libs/gateway-session/src/acp_options.rs) · [来源校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [回环断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

续轮是这次回归的重点。当前网关在每轮结束时关闭受管 ACP 进程并撤销请求中继。Snow v4 的 ACP 实现将提示和工具消息写入进程内会话，`session/load` 从原生会话目录尝试读取且映射为角色与正文。当前绑定链路能否在第二轮重新获得带 ID 的结构化工具历史仍待实测。若续轮缺失，记录第一次差异并核对受审制品的 ACP 持久化与恢复路径。Apple 芯片的隔离 `cli_local` 对照及两种架构的真实账户回执均待验。 [网关 ACP 请求](../../../../../crates/libs/llm-runtime/src/acp/request.rs) · [历史本机与客户端来源验收](../../../../shiju/acp-model-source/evidence/snow.md)

## 统一回归入口

分别用 `rustc -vV` 确认原生主机。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的安装树。树内需提供上述 v4 运行时、配套依赖、npm 的 `node_modules/.bin/snow` 相对链接及 `bin/node`。运行时目录下的受审入口及符号链接会由验收器重新校验。绑定测试在每个架构预期命中 1 项，Apple 芯片包含三个隔离分支，Intel 包含两个隔离分支且无需设置运行时目录。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_snow -- --ignored --exact --nocapture
```

在对应的原生主机运行驱动测试，确认归一化用例命中 1 项。另在 Intel 主机运行门控用例，预期命中 1 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_model_source_snow_launch_matches_protocol_selection_for_padded_metadata
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_snow_intel_keeps_only_cli_local
```

保留实际 OS、Rust host、源码版本、退出码、有效测试数及脱敏回执。Apple 芯片另记录制品版本与摘要、两轮、工具 ID 和结果、取消及撤权后的推理计数。Intel 记录两次选模拒绝及各自的零推理计数。
