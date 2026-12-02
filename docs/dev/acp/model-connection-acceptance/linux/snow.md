# Snow Linux 模型连接静态记录

受管安装为 `snow-ai@0.9.14`，使用 `snow-0.9.14-model-source-v5/node_modules/.bin/snow --acp` 启动。入口解析为 `node_modules/snow-ai/bundle/cli.mjs`，两架构的补丁后入口 SHA-256 均为 `e041f175238895b5cfb109af8da186de61770537b811d8e6414c7e1e2f6515eb`。夹具通过正式安装发现核对该入口，Linux 安装 profile 同时校验依赖锁、Linux MCP 投影和架构对应的搜索助手。 [固定制品清单](../../../../../patches/acp-model-source/snow/linux.json) · [Linux 安装 profile](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/snow.rs)

| 原生 Rust host | 固定 ripgrep 1.18.0 助手 | 助手 SHA-256 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `@vscode/ripgrep-linux-x64`，ELF Machine 62 | `193906679498de4d939345b937fa24e0e69a03c244bd70c859f5e41232713f21` | 待采集 |
| `aarch64-unknown-linux-gnu` | `@vscode/ripgrep-linux-arm64`，ELF Machine 183 | `e152ea689d6e8420357e592f0d8253b96476c164118ca3e6e13074fa1705ddda` | 待采集 |

## 正式选模与协议

旧聊天路径统一拒绝 ACP 绑定连接。共享提交 `5fe52fb082` 改用连接准入，提交 `bd6c7fe149` 将平台限制前移至正式选模。Linux Snow 发布 `cli_local`，`session_model` 能力为 `UnsupportedCli`。两个 GNU 架构各有 Chat API key 和 ChatGPT GPT-6.1 Sol Responses 分支。共用验收入口为每个分支建立独立的合成连接，调用正式选模，预期返回平台限制和零上游推理请求。两个场景均止于选模，夹具中的协议字段用于描述待选组合。 [Linux 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/snow.json) · [正式选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [零推理断言](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs)

共享驱动按配置选择 SDK 协议。OpenAI Chat 与 Responses 分别使用 `requestMethod=chat` 和 `requestMethod=responses`，网关私有中继的 Snow 配置以 `/v1` 为基路径。Chat 还要求模型支持 temperature。Linux 的平台门控先于这些协议和模型能力校验，当前两个绑定组合均待补实际拒绝回执。原生绑定正向、连续两轮、工具 ID 和结果回放、取消与撤权均等待 Linux 隔离和协议证据收口后回归。ChatGPT 真实账户单独待验。 [Snow 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/snow.rs) · [macOS 用例参考](../macos/snow.md)

## 统一回归

分别用 `rustc -vV` 核对原生目标。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据的固定版安装树，保留 `config/acp-runtime` 内的相对启动链接、补丁和原生助手，并确保 `bin/node` 或系统路径有本架构 Node.js。记录实际 OS、Rust host、Node.js、Snow 版本、源码和已安装制品摘要。绑定入口每架构预期命中 1 项，保留 `acp-bound-runtime`、`acp-bound-result` 及实际退出码。

```sh
(umask 077 && python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_snow -- --ignored --exact --nocapture)
```

正向 `cli_local` 对照沿用 Linux 深度接入探针。探针用 0700 的私有 `SNOW_CONFIG_DIR` 和 0600 的配置文件向回环 `/v1/chat/completions` 发请求，检查全访问授权、两轮历史、取消后续轮和网关重启恢复。独立的 MCP 投影候选探针检查工具调用 ID、结果与撤权，正式 Linux 会话的 MCP 投影仍受门控。 [Linux 原生验收入口](../../mcp-acceptance/linux/snow.md) · [网关探针](../../../../../scripts/acp_skill_coexistence/snow_linux_acceptance.py)

本轮未运行 Cargo、红绿灯、单测或实机探针，实际运行用例数为 0。退出码、实际请求协议、脱敏认证布尔值、回环完成情况及真实账户结果均待采集。
