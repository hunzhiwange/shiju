# Qoder CLI · macOS 绑定模型连接

2026-12-06 更新。Apple 芯片开发网关在受管 Qoder 1.1.88 上接通了已绑定的官方 OpenAI Token Sharing，保留工具续轮所需的 Responses 推理状态。Chat API key 的原生回环在请求字段比对处失败，Intel 实机待验。 [订阅复验](../../ACP验收.md#qoder-回执openai-订阅)

| 原生 Rust host | 制品与当前门控 | 网关夹具预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受管 `@qoder-ai/qodercli@1.1.88`，安装修订 `qoder-1.1.88-model-source-v3`。入口 `qodercli --acp`，目标 bundle SHA-256 为 `a1f407619fbc3fcf771a2512c385ec318680b407dd1c113d45ec713cd20bd225`，会话模型桥为 `8f7e62c52c13a8ed8449a12a168b4bc9971538f80aaf494eb7924c554974eea8`。生产能力要求制品通过核验。 | 支持工具的 API key 模型经 Chat 完成两轮、回放 `Read` 工具调用及同一 ID 的结果，再验证取消与撤权。绑定官方订阅允许 Chat → Responses，API key 的 Responses 路径在选模阶段拒绝。 |
| `x86_64-apple-darwin` | 当前 macOS 客户端模型平台门控仅覆盖 arm64。Intel 原生安装和供应商配置待验。 | API key 和 ChatGPT 都应在选模阶段按平台拒绝，推理零请求。这两个选模场景无需启动 CLI。 |

[受管制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [平台与协议门控](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [双架构绑定夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/qoder.json)

旧聊天入口曾统一拒绝绑定模型。当前共享选模路径先核对已审制品与模型工具能力，再为绑定连接选择与 CLI 匹配的原生协议。Qoder 启动驱动写入会话私有的 `settings.json` 和 `model.json`，配置仅含该会话的回环中继令牌。受管分支固定回环端点，并由 Qoder 的原生 AgentLoop 发送 `POST /v1/chat/completions`。仓库已有 Darwin arm64 的技能共存回执，覆盖同版 v2 的 Chat 推理和原生 `Read`。该回执的入口与本卡的供应商连接流程不同，本卡此前的统一拒绝依据来自旧选模路径，两个阶段的结论分别留证。 [当前选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [Qoder 启动驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/qoder.rs) · [受管模型桥](../../../../../patches/acp-model-source/qoder/README.md) · [历史 arm64 回执](../../skill-coexistence/qoder.md)

官方 `cli_local` 路径沿用 Qoder CLI 登录状态。CLI 的 BYOK 向导面向具备权益的个人账号，所用供应商、模型和凭证字段由账号目录决定，官方支持通过 `/model` 的 Custom 向导配置。官方 `settings.json` 手写 BYOK 不适用。受管分支的私有配置属于 ShiJu 中继路径，官方账号自定义模型的隔离和 ACP 使用仍需另验。获授权后在独立 HOME 与独立 `QODER_CONFIG_DIR` 核对登录、目录权益、模型切换、实际模型请求及配置落点。 [Qoder ACP 登录](https://docs.qoder.com/cli/acp#login-and-usage) · [CLI 自定义模型](https://docs.qoder.com/cli/custom-models) · [Qoder 配置目录](https://docs.qoder.com/cli/authentication)

## 统一回归

分别在原生 Apple 芯片和 Intel 主机运行 `rustc -vV`。Apple 芯片须将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向专用无凭据暂存树，按夹具路径放置受审的完整 v3 npm 安装，保留 `.bin/qodercli` 的相对符号链接，并放置可在隔离环境执行的原生 `bin/node`。在暂存环境记录 Node、Qoder 版本及两个固定文件的 SHA-256。Intel 选模对照无需准备制品。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_qoder -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound::qoder_macos::qoder_macos_fixture_resolves_read_and_restricts_intel_to_selection -- --exact
```

红灯与绿灯使用同一定向入口。每种架构的端到端命令预期命中 1 项，含 2 个隔离场景。Apple 芯片的回环正向场景使用合成 API key。首轮让原生 `Read` 读取独立工作区中的合成文件，检查同一调用 ID 和结果标记在首轮续请求及第二轮中回放。第三轮取消并等待上游流关闭，撤权后再次发送应拒绝且推理计数保持不变。按实际结果记录源码版本、退出码、命中数及脱敏的 `acp-bound-runtime` 和 `acp-bound-result`。真实供应商端点和独立 `cli_local` 另行记录。
