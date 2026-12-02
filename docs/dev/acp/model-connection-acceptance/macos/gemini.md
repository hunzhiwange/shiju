# Gemini CLI macOS 绑定模型连接静态记录

2026-12-02。已编写回归夹具和断言单测。红灯、绿灯、Cargo 检查、编译、单测和实机均未执行，实际测试数为 0。实际 OS、Rust host、运行时版本与摘要、进程退出码、推理请求数及认证布尔值待统一回归采集。

| 原生目标 | 制品与预期门控 | 待验分支 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受审 Gemini CLI `0.66.0`，npm 修订目录 `gemini-0.66.0-model-source-v3`。入口 `node_modules/.bin/gemini --experimental-acp` 指向 `bundle/gemini.js`。合同入口 SHA-256 为 `f48ad00f929e699361d442440e89a70ab08342f9042ea22f99f0e9ff4bf60ba6`。 | 已选 API key 连接使用原生 Gemini 协议，两次同会话回复，核对工具回放、取消和撤权。ChatGPT 刷新后选模预期按协议拒绝，推理请求为零。 |
| `x86_64-apple-darwin` | 当前生产门控只在 Darwin arm64 发布 Gemini `session_model`。`cli_local` 保留原生路径。 | 无运行时的隔离场景分别选择 Gemini API key 和 ChatGPT，预期均在选模阶段按平台拒绝，推理请求为零。Intel 的原生 `cli_local` 待独立制品和获授权配置。 |

[受管制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [正式驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini.rs) · [平台门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/gemini.json)

旧流入口统一拒绝已绑定供应商连接。共享修复 `5fe52fb082` 在正式选模入口按受审平台、原生协议及模型能力判定。Gemini 的客户端协议为 Gemini，当前绑定准入要求原生路由。GPT-6.1 Sol 的 ChatGPT 连接使用 Responses，因此在 Apple 芯片预期按协议拒绝。私有启动配置向受管 Gemini 提供回环地址及短期中继令牌。管理员自有路由或认证配置发生冲突时，驱动按既有策略停止启动。

[绑定选模](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [历史 Darwin arm64 技能共存回执](../../skill-coexistence/gemini.md)

回环用例通过正式网关创建并选择连接，再从聊天入口启动真实 ACP。对端只接受目标模型的 `streamGenerateContent?alt=sse` 和选中连接的合成 `x-goog-api-key`，记录认证布尔值。两条同批 `read_file` 分别读取夹具文本和一像素 PNG，同轮续接和下一轮核对两个独立的调用 ID、同组结果、`thoughtSignature` 和图片字节。取消轮核对停止确认和回环断流。撤权后再次聊天，核对选定模型拒绝和推理请求数无增长。

原生 ACP 常规提示流式执行。非流式 `generateContent` 及签名、媒体和拒绝边界由现有 Gemini HTTP 中继用例对照，统一回归时另跑。两种架构的 `cli_local` 使用各自独立配置和获授权账户。真实供应商推理和账户授权回执待采集。

[Gemini HTTP 中继用例](../../../../../crates/libs/model-relay-http/src/host_migration_46_tests/gemini_http_tests.rs) · [受审会话历史补丁](../../../../../patches/acp-model-source/gemini/gemini-cli-0.66.0-history.patch)

## 统一回归

在两个原生目标分别执行 `rustc -vV`。Apple 芯片将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据暂存树，包含夹具指定的完整受审 npm 目录和本机 Node 可执行文件 `bin/node`。保留 npm 启动器在暂存树内的相对链接。Intel 的选模拒绝用例无需安装运行时。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_gemini -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support gemini_macos_card_contract
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib --features model-connection-test-support gemini_macos_exchange_checks_signature_distinct_ids_and_media_bytes
python3 scripts/cargo_slot.py cargo test -j 1 -p model-relay-http --lib model_protocol_018_gemini_http_tools_stream_metadata_errors_and_cancel
```

绑定入口每个原生目标预期精确命中 1 项，分别包含两个隔离场景。收集实际源码版本、命令和退出码、命中数及脱敏的 `acp-bound-runtime` 与 `acp-bound-result`。保留合同拒绝、回环结果与真实账户结果各自的回执。
