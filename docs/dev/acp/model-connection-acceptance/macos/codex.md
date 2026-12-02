# Codex CLI macOS 模型连接静态记录

源码基线为 `e444c83ff4`。本轮仅核对源码、安装合同与历史回执，未执行 Cargo、单元测试、红绿灯或原生验收，实际命中 0 项。两种架构的本轮 OS、Rust host、退出码、推理协议与认证布尔值均待采集。

| 原生目标 | 当前制品与门控 | 待验分支 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 合同固定 Codex ACP `2.5.0` 与 Codex CLI `0.165.0`。受管 ACP 入口位于 `config/acp-runtime/codex-2.5.0-model-source-v2/node_modules/.bin/codex-acp`，解析到 JS 入口，合同 SHA-256 为 `e0dfd526b28929c04500f2706e5b4fbfab9b3243eb4233463171985e54e1f263`。工作台还校验 Darwin ARM64 原生引擎 SHA-256 `a45099154d7fb4a5ed8a56f40966a95deb938e508bab23e6985035c709e9a85a`。 | 正式聊天入口的 API key 和 ChatGPT 回环、续轮、取消、撤权，以及错误协议拒绝。工作台受管入口、独立 `cli_local` 与真实账户单独留证。 |
| `x86_64-apple-darwin` | 当前模型来源门控仅提供 `cli_local`，受管工作台模块仅在 Apple 芯片启用。负向夹具固定同一个架构无关的 JS 入口摘要。Intel 原生引擎版本、二进制摘要及隔离安装待核验。 | API key 和 ChatGPT 分别在选模阶段拒绝，推理请求均为零。`cli_local` 需要 Intel 原生引擎和独立配置。 |

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [安装路径与校验](../../../../../crates/libs/acp-agent-registry/src/managed_runtime.rs) · [模型来源门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [工作台制品校验](../../../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/managed_codex.rs)

旧版 `stream_inner` 遇到 ACP 与绑定连接时统一返回 `Use the official client's local model source for this connection`。共享改动 `5fe52fb082` 接通按适配器、部署和连接修订验证的授权中继。正式 Codex 驱动固定客户端协议为 Responses，以 `cli --shiju-model-source` 启动，并将会话私有历史与单次启动的中继配置放在不同目录。源码未指向需要单独修改的 macOS Codex 生产分支。 [当前准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Codex 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codex.rs) · [原生工作台分发](../../../../../crates/vw-agent/src/gateway/api/handlers/cli_workbench/terminal/native.rs)

Apple 芯片的网关夹具要求 API key 与回环 OAuth 签发的 ChatGPT 连接各自请求所选模型的 `/v1/responses`。首轮以 Codex 原生 `exec_command` 读取合成工作目录中的 `models.json`，同一调用 ID 的输出触发首轮末帧。第二轮继续原网关会话并检查已回放的工具 ID 与首轮答复。夹具的历史断言使用固定 JSON Pointer，需在原生回归中核对历史项位置。取消场景等待推理开始后关闭下游，撤权后检查推理请求数不增长。绑定 Messages 的反例应在选模时拒绝并保持零推理请求。 [Codex 夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/codex.json)

历史 Darwin ARM64 直接 ACP 回环曾执行具名 MCP 工具并按同一 ID 回传结果。新增单测检查原生 Responses 中继保留 namespace 和工具调用 ID，同时拒绝将客户端内联 ID 用作服务端引用。另有 Chat → Responses 的 namespace、工具续轮和终帧用量测试。本轮网关夹具使用 Codex 内置工具。当前制品上的具名 MCP 续轮、线程重开后的私有历史和工作台原生链路仍待验收。真实 ChatGPT 账户回执需要单独获授权。 [历史具名 MCP 回环](../../mcp-policy-audit/coexistence/codex.md) · [历史终帧回执](../../mcp-acceptance/codex.md) · [原生中继单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codex_macos_tests.rs) · [兼容转换测试](../../../../../crates/libs/model-protocol/src/responses_tests.rs)

## 统一回归入口

在两个目标机分别用 `rustc -vV` 核对原生 host，核实当前 JS 与本架构引擎的版本和摘要。准备无凭据的受管安装树，将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向该树，原生 `node` 放入该树的 `bin`。下列网关目标每种架构预期命中 1 项。Apple 芯片在同一测试中运行三个隔离场景，Intel 运行两个隔离场景。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_codex -- --ignored --exact --nocapture
```

模型来源和原生中继单测在 Apple 芯片预期命中 2 项，在 Intel 预期命中 3 项。namespace 与终帧的兼容转换过滤条件预期命中 2 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_codex_
python3 scripts/cargo_slot.py cargo test -j 1 -p model-protocol --lib acp_model_source_relay_responses_codex_replays_namespaced_and_custom_tools
```

原生回执只保存 OS、Rust host、版本与摘要、命令和退出码、实际命中数、协议、脱敏认证布尔值及实际执行的分支。
