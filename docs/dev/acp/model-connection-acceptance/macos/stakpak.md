# Stakpak macOS 模型连接静态记录

源码基线包含 `5fe52fb082` 的共享准入和 `20f8c0ed88` 的共用回归接线。红灯、绿灯、Cargo 检查、单元测试及原生验收均未执行，实际测试数为 0。这段基线记录先于 2026-12-07 订阅复验。

| 原生目标 | 当前合约 | 回归状态 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 0.3.88 v4，入口 `config/acp-runtime/stakpak-0.3.88-model-source-v4/stakpak`。启动器 SHA-256 为 `4bd47c48b5d0dd2524306ce968f2dced20abd7714ddbe5e7938972671b45b97e`。安装回执校验固化源归档、补丁和本次原生制品摘要。 | 绑定的官方 ChatGPT Token Sharing 接通 Chat → Responses。键 Chat 回环和原生 `cli_local` 待验。历史 Darwin arm64 技能探针所用原生制品 SHA-256 为 `901b4822f4c028fb32c3acdb3892d649696bed981abf131475bd1b55f6349e5c`。 |
| `x86_64-apple-darwin` | 安装器和受管会话模型能力只覆盖 Darwin arm64。Intel 保留独立的 `cli_local` 来源。 | 新增无制品网关用例，预期 API key 和 ChatGPT 两种连接均在选模时拒绝，推理上游零请求。原生 `cli_local` 需用 Intel 可执行文件和私有配置另验。 |

## 协议与授权

历史 `stream_inner` 对 ACP 的绑定连接统一报 `Use the official client's local model source for this connection`。共享修复现在要求活动模型、工具能力、受审当前平台入口和可执行的原生协议授权。Stakpak 的原生协议是 OpenAI Chat Completions。回环 API key 用例预期请求 `POST /v1/chat/completions` 并校验所选连接的认证。Stakpak 驱动在私有运行目录生成 TOML 和单模型目录，`shiju-session` 的 `api_key` 是会话中继令牌。真正的供应商 API key 由网关在上游请求中附加。启动器使用私有 `HOME` 和 `TMPDIR`，将原生进程网络限制在回环。单元用例覆盖未审查入口在写入配置前被拒绝。 [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs) · [安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [历史技能回执](../../skill-coexistence/stakpak.md)

在 macOS ARM，ChatGPT 连接的上游为 Responses。受管 Stakpak 使用已绑定的官方 OpenAI Token Sharing Chat → Responses 路由。原生 Chat 请求发送固定的 `temperature: 0.0`，中继在该订阅路由上校验并移除此默认值，保留工具调用和对应的结果。ARM64 夹具预期选模通过。 [绑定选模](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/stakpak.json)

Intel 的生产 `PUT /session/{session_id}/acp-model-source` 从架构能力读取 `session_model` 的 `UnsupportedCli`，在解析模型及准备 ACP 启动前返回 HTTP 400。两项夹具分别建立并选中回环 API key 和 ChatGPT 连接，再校验平台拒绝文案与零推理请求。单元用例按同一能力校验函数固定受管来源拒绝及 `cli_local` 通过的预期。 [网关入口](../../../../../crates/libs/gateway-session/src/acp_options.rs) · [来源校验](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [架构能力](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs)

## 统一回归入口

平台夹具已接入 `acp_bound_macos_stakpak`。ARM64 正向场景定义两个完成回合、`stakpak__view` 调用及同一 ID 的结果回放、第三轮取消及撤权后的零新增推理。任务 136 已接入私有工作区文件、当前会话固定参数的一次性审批及结果标记校验。消息位置、相对路径参数和原生权限载荷仍待首跑确认。若反馈模型输出限制不足，共用探针支持配置历史夹具使用的 16000 上限。 [共用探针](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [审批接线](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests/stakpak_macos.rs)

使用 `rustc -vV` 分别记录两类原生主机，两种架构的端到端命令均预期命中 1 项。ARM64 用不含凭据的完整 v4 安装树设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。Intel 直接运行无制品场景，预期输出两条 `phase=selection rejected=true inference_requests=0` 及对应的 `artifact=unavailable` 回执。门控单元用例在 ARM64 预期命中 1 项，在 Intel 预期命中 2 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_stakpak -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_stakpak_
```

记录实际源码、原生目标、Stakpak 版本和摘要、退出码、命中数、协议、认证布尔值及执行分支。真实账户及 `cli_local` 使用独立获授权的私有环境另行留证。
