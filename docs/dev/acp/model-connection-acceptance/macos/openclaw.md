# OpenClaw macOS 绑定模型连接

2026-12-02 静态记录。本轮未运行 Cargo、单测、红绿灯或原生 ACP，实际执行测试数为 0。未采集实际 OS、Rust host、版本回显、命令退出码、模型请求或认证布尔值。

| 原生目标 | 制品与门控 | 统一回归预期 |
| --- | --- | --- |
| `aarch64-apple-darwin` | 受管 npm 包 `openclaw@2026.10.10`，安装修订 `openclaw-2026.10.10-model-source-v3`。正式入口为 `node_modules/.bin/openclaw acp`，受限启动核验 v3 的入口、技能扫描器和 stdio 传输。 | API key 连接以 Chat 完成两轮、原生工具结果回放、取消和撤权。Responses 型 ChatGPT 连接在选模阶段按协议拒绝，推理零请求。 |
| `x86_64-apple-darwin` | 当前受管安装、`session_model` 和受限 Seatbelt 启动仅覆盖 Apple 芯片。夹具在 Intel 只检查选模拒绝。 | API key 与 ChatGPT 均按平台拒绝，推理零请求。`cli_local` 的原生制品、原生账户及独立 Gateway 对照待核验。 |

Apple 芯片历史验收的 v3 缓存中，入口 `openclaw.mjs` 的 SHA-256 为 `469e60c9f60b615ff71c985a54238ee532a8f949866d76aebe7d6e4bc7219902`。同树两个补丁文件的 SHA-256 与当前制品合同一致。此处只读取缓存文件计算摘要，未启动该制品。历史模型来源和受限 Gateway 回执各有独立运行条件。

[制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/contracts.json) · [历史模型来源回执](../../../../shiju/acp-model-source/evidence/openclaw.md) · [历史受限 Gateway 回执](../../skill-coexistence/openclaw.md)

聊天入口曾统一拒绝绑定连接。共享修复 `5fe52fb082` 以平台、正式驱动及选定供应商路由进行准入。OpenClaw 的 ACP stdio 进程是私有 Gateway 的桥接器，Gateway 使用 `openai-completions` 向会话私有中继发起 Chat 请求。主模型、图像模型及辅助代理均指向绑定别名，备用模型列表为空。子进程凭据限于该会话的中继令牌和私有 Gateway 令牌。原生 Chat 路由具备工具能力时可通过已有准入，当前 ChatGPT 连接仅有 Responses 授权路由，选模无对应 Chat 路由。生产能力门控沿用现有规则。

[绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [会话配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs) · [受限启动器](../../../../../patches/acp-model-source/openclaw/launcher.py)

Apple 芯片夹具通过正式网关启动受限 ACP。工作区与运行时和私有状态分离，只放置合成读取探针。第一轮原生 `read` 的结果请求及第二轮检查同一工具调用 ID、工具名和探针正文。取消轮要求上游流关闭，撤权后重试要求拒绝且推理计数保持不变。ChatGPT 对照使用回环授权，分别断言平台或协议错误。真实账户、用户配置与 `cli_local` 对照均待验。

[双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/openclaw.json) · [驱动合同单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw_macos_tests.rs)

## 统一回归

分别在两个原生目标记录 `rustc -vV`。Apple 芯片需将 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 指向无凭据暂存树，保留完整受管 v3 目录及相对 npm 链接，将原生 Node 放入暂存树的 `bin/`，确认系统 Python 3 与 Seatbelt 可用。记录暂存入口的实际版本及摘要。Intel 的选模拒绝场景无需暂存树。每个原生目标的端到端入口应命中 1 项，驱动合同应命中 2 项。

```sh
python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_openclaw -- --ignored --exact --nocapture
python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_macos_openclaw_
```

留存源码版本、实际 OS 与架构、命令及退出码、命中数、请求协议与脱敏认证布尔值。分别归档合同拒绝、运行条件缺失、绑定回环和获授权的真实账户结果。关闭路径另核对受限 Gateway 与桥接子进程回收、私有端口关闭和短期中继撤销。
