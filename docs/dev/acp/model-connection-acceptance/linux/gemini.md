# Gemini CLI Linux 模型连接静态记录

2026-12-02 静态核对。本轮实际运行 0 项。红灯、绿灯、Cargo 检查、编译、单元测试、原生回环与真实账户验收均待统一回归。

| 原生 Rust host | 固定制品 | 原生回执 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | Gemini CLI 0.66.0，npm `x64`，JavaScript-only 布局 | 待采集 |
| `aarch64-unknown-linux-gnu` | Gemini CLI 0.66.0，npm `arm64`，JavaScript-only 布局 | 待采集 |

两架构使用 `config/acp-runtime/gemini-0.66.0-model-source-v4/node_modules/.bin/gemini --experimental-acp`。入口目标 `bundle/gemini.js` 的合同 SHA-256 为 `f48ad00f929e699361d442440e89a70ab08342f9042ea22f99f0e9ff4bf60ba6`。前序 Linux 安装器校验 npm 归档完整性及补丁产物，正式发现复核启动项、文件哈希、npm 锁和可执行权限。注册表的 `ReviewedLocal` 只设本机发现，`discover_host` 为空。双架构夹具通过 `installed` 核对正式发现的入口和摘要。 [Linux 安装与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/linux_profiles/gemini.rs) · [制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [Linux 补丁摘要](../../../../../patches/acp-model-source/gemini/linux-hashes.json) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/linux/gemini.json)

## 连接与协议

旧聊天入口对 ACP 的绑定连接统一拒绝。共享修复 `5fe52fb082` 改为按正式驱动和原生协议判断。Linux 的 Gemini 仍缺经过原生验证的 `session_model` 驱动。正式选模在创建私有中继和启动 ACP 前返回 `UnsupportedCli`。夹具分别创建并选择合成 Gemini API key 和合成 ChatGPT 连接，两种情形均预期在选模阶段拒绝且上游推理请求为零。实际拒绝回执待采集。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

- **Gemini API key**。驱动使用 Gemini 协议。单元用例核对原生路由选中 Gemini 和 `x-goog-api-key` 认证。正式绑定聊天的两轮、取消、撤权后零新增请求仍需 Linux 私有中继与真实 ACP 回执。两种架构待核对 `streamGenerateContent?alt=sse` 的实际请求、并行工具的独立调用 ID、结果回放、`thoughtSignature` 和媒体字节。现有 Gemini HTTP 中继用例覆盖 `generateContent`、`streamGenerateContent` 以及原生请求字段传递。 [Gemini 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini.rs) · [HTTP 中继用例](../../../../../crates/libs/model-relay-http/src/host_migration_46_tests/gemini_http_tests.rs)
- **ChatGPT GPT-6.1 Sol**。上游使用 Responses，当前绑定合同要求原生协议一致，单元用例覆盖这项协议不匹配。Linux 正式选模先命中平台门控。平台取得绑定启动证据后，仍需单独记录协议拒绝与零推理请求回执。 [Linux 协议单元用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini_linux_tests.rs)
- **本机来源**。前序探针在私有 Gemini HOME 写入原生配置，以合成认证和 Gemini 回环覆盖两轮与取消。直接 ACP 探针另覆盖工具调用 ID、结果与续轮。回环与真实获授权账户分别取证，两架构结果均待采集。 [前序 Linux 验收](../../mcp-acceptance/linux/gemini.md) · [前序探针](../../../../../scripts/acp_skill_coexistence/gemini_linux_acceptance.py)

## 统一回归

分别在两种原生 GNU 主机运行 `rustc -vV`，核对 Node 和 Gemini CLI 的实测版本与入口摘要。将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据暂存树，按夹具路径保留完整受管 npm 目录、树内相对链接和执行位。前序探针另外需要原生 Node.js 22 或更高版本、npm、GNU patch 和 Python 3.10 或更高版本。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_gemini -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_gemini_
python3 scripts/cargo_slot.py cargo test -j 1 -p model-relay-http --lib model_protocol_018_gemini_http_tools_stream_metadata_errors_and_cancel
```

绑定入口预期每架构命中 1 项，内含 2 个隔离选模拒绝场景。运行后保存实际 OS、Rust host、源码版本、制品版本与摘要、命令、退出码、命中数及脱敏回执。零请求场景的推理协议及认证布尔值填不适用。正向回环以及真实账户的请求协议、认证布尔值与结果分别留证。
