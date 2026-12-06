# OpenClaw macOS 绑定模型连接

2026-12-06 更新 Apple 芯片上的 OpenAI 订阅路由合同。

| 原生目标 | 制品与门控 | 统一回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受管 npm 包 `openclaw@2026.10.10`，安装修订 `openclaw-2026.10.10-model-source-v3`。正式入口为 `node_modules/.bin/openclaw acp`，受限启动核验 v3 的入口、技能扫描器和 stdio 传输。 | 原生 Chat API key 连接和 Chat → Responses 订阅连接分别完成两轮、原生工具结果回放、取消和撤权。 |
| `x86_64-apple-darwin` | 当前受管安装、`session_model` 和受限 Seatbelt 启动仅覆盖 Apple 芯片。夹具在 Intel 只检查选模拒绝。 | API key 与 ChatGPT 均按平台拒绝，推理零请求。`cli_local` 的原生制品、原生账户及独立 Gateway 对照待核验。 |

Apple 芯片历史验收的 v3 缓存中，入口 `openclaw.mjs` 的 SHA-256 为 `469e60c9f60b615ff71c985a54238ee532a8f949866d76aebe7d6e4bc7219902`。同树两个补丁文件的 SHA-256 与当前制品合同一致。此处只读取缓存文件计算摘要，未启动该制品。历史模型来源和受限 Gateway 回执各有独立运行条件。

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史模型来源回执](../../../../shiju/acp-model-source/evidence/openclaw.md) · [历史受限 Gateway 回执](../../skill-coexistence/openclaw.md)

OpenClaw 的 ACP stdio 进程连接会话私有 Gateway，使用 `openai-completions`。Apple 芯片上的订阅转换只接受带有效 OpenAI 连接绑定的 ChatGPT Token Sharing 授权，目标为官方 Responses 端点。子进程凭据限于会话中继令牌和私有 Gateway 令牌。OpenAI 订阅请求关闭服务端存储，网关按连接修订与会话绑定回放工具结果及加密推理状态。

完全访问会话的受管 Browse stdio 配置保留 `OPENCODE_BROWSER_AUTO_UPDATE=off`。网关核对受管版本目录、真实可执行路径、服务名和固定 `mcp` 参数。受限会话继续使用原有审批路径。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [会话配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs) · [受限启动器](../../../../../patches/acp-model-source/openclaw/launcher.py)

Apple 芯片夹具通过正式网关启动受限 ACP。工作区与运行时和私有状态分离，只放置合成读取探针。第一轮原生 `read` 的结果请求及第二轮检查同一工具调用 ID、工具名和探针正文。订阅夹具使用回环授权，额外检查原生 Responses 请求关闭存储并请求加密推理状态。取消轮要求上游流关闭，撤权后重试要求拒绝且推理计数保持不变。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/openclaw.json) · [驱动合同单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw_macos_tests.rs)

## 统一回归

分别在两个原生目标记录 `rustc -vV`。Apple 芯片需将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据暂存树，保留完整受管 v3 目录及相对 npm 链接，将原生 Node 放入暂存树的 `bin/`，确认系统 Python 3 与 Seatbelt 可用。记录暂存入口的实际版本及摘要。Intel 的选模拒绝场景无需暂存树。每个原生目标的端到端入口应命中 1 项，驱动合同应命中 3 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_openclaw -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_openclaw_
```

留存源码版本、实际 OS 与架构、命令及退出码、命中数、请求协议与脱敏认证布尔值。分别归档合同拒绝、运行条件缺失、绑定回环和获授权的真实账户结果。关闭路径另核对受限 Gateway 与桥接子进程回收、私有端口关闭和短期中继撤销。
