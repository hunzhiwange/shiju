# Stakpak macOS 模型连接静态记录

源码基线为 `e7e550e8f9` 的网关验收入口，含 `5fe52fb082` 的共享准入。红灯、绿灯、Cargo 检查、单元测试及原生验收均未执行，实际测试数为 0。当前记录无本轮退出码、认证布尔值或真实账户回执。

| 原生目标 | 当前合约 | 回归状态 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 0.3.88 v4，入口 `config/acp-runtime/stakpak-0.3.88-model-source-v4/stakpak`。启动器 SHA-256 为 `4bd47c48b5d0dd2524306ce968f2dced20abd7714ddbe5e7938972671b45b97e`。安装回执校验固化源归档、补丁和本次原生制品摘要。 | 流式 Chat 绑定、ChatGPT 选模拒绝、原生 `cli_local` 和真实账户均待验。历史 Darwin arm64 技能探针所用原生制品 SHA-256 为 `901b4822f4c028fb32c3acdb3892d649696bed981abf131475bd1b55f6349e5c`。 |
| `x86_64-apple-darwin` | 安装器和会话模型能力只覆盖 Darwin arm64。Intel 保留独立的 `cli_local` 来源。 | 缺 Intel 受审受管制品。单元用例已登记拒绝受管来源，原生 `cli_local` 需用 Intel 可执行文件和私有配置另验。 |

## 协议与授权

历史 `stream_inner` 对 ACP 的绑定连接统一报 `Use the official client's local model source for this connection`。共享修复现在要求活动模型、工具能力、受审当前平台入口和可执行的原生协议授权。Stakpak 的原生协议是 OpenAI Chat Completions。回环 API key 用例预期请求 `POST /v1/chat/completions` 并校验所选连接的认证。Stakpak 驱动在私有运行目录生成 TOML 和单模型目录，`shiju-session` 的 `api_key` 是会话中继令牌。真正的供应商 API key 由网关在上游请求中附加。启动器使用私有 `HOME` 和 `TMPDIR`，将原生进程网络限制在回环。单元用例覆盖未审查入口在写入配置前被拒绝。 [驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs) · [安装合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [历史技能回执](../../skill-coexistence/stakpak.md)

当前 ChatGPT 连接只提供 Responses 上游合同。Stakpak 的绑定选模准入以原生 Chat 路由判定，夹具预期 `gpt-6.1-sol` 在选模时被拒绝且推理上游为零。这个拒绝分支适用于装有受审制品的 ARM64，Intel 首先触发来源门控。 [绑定选模](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/stakpak.json)

## 统一回归入口

平台夹具已接入 `acp_bound_macos_stakpak`。正向场景定义两个完成回合、`stakpak__view` 调用及同一 ID 的结果回放、第三轮取消及撤权后的零新增推理。任务 136 需在共用验收入口为 Stakpak 准备含 `STAKPAK_BOUND_TOOL_RESULT` 的私有工作区文件 `stakpak-bound-probe.txt`，按当前会话和只读工具参数处理权限事件。回放应同时核对调用 ID 和结果标记。现有探针以固定 JSON Pointer 匹配，消息位置、文件参数使用相对路径的行为及结果格式需要原生首跑确认。历史夹具设置 16000 的生成上限以覆盖 Stakpak 上下文请求。如首跑触及该限制，需通过共用夹具提供等效模型配置。 [共用探针](../../../../../crates/vw-agent/src/provider/connections/acp_bound_tests.rs) · [历史审批入口](../../../../../scripts/verify_acp_skill_coexistence.py)

使用 `rustc -vV` 分别记录两类原生主机。ARM64 用不含凭据的完整 v4 安装树设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，按任务 136 补齐上述接线后运行端到端入口。两种架构均运行门控单元用例，ARM64 预期命中 1 项，Intel 预期命中 2 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_stakpak -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_stakpak_
```

记录实际源码、原生目标、Stakpak 版本和摘要、退出码、命中数、协议、认证布尔值及执行分支。真实账户及 `cli_local` 使用独立获授权的私有环境另行留证。
