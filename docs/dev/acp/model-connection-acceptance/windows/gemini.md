# Gemini CLI · Windows 模型连接静态记录

| 原生 Rust host | 固定候选 | 生产合约状态 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Gemini CLI 0.66.0、Node 22.22.3 x64、ConPTY 1.1.0 x64 | `pending` |
| `aarch64-pc-windows-msvc` | Gemini CLI 0.66.0、Node 22.22.3 ARM64、ConPTY 1.1.0 ARM64 | `pending` |

两种架构均使用候选入口 `node.exe bundle/gemini.js --experimental-acp`。共用 npm 归档 SHA-256 为 `269734d35287fbd8ed2982534258ecf4a95f184b6e06e6732e0d6850c28701d9`，合约另固定各架构的 Node、ConPTY 及历史补丁输入摘要。任务 41 已记录第一个断点为生产安装与发现缺少受审的 Node/npm 启动入口。接线还需验证 Windows DACL、重解析点、Job 进程隔离、私有历史目录和管理员设置合并。 [前序制品与隔离记录](../../windows/gemini.md) · [双架构制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/gemini.json)

共享提交 `5fe52fb082` 把旧 `stream_inner` 的 ACP 绑定连接统一拒绝改为按受管能力、模型工具能力和原生协议准入。`source_protocol` 将 Gemini CLI 固定为 Gemini 协议。路由层的静态正向对照覆盖 Gemini 原生端点、`x-goog-api-key`、文本、流式与工具能力。Gemini → Responses 在当前绑定合同下无可用路由，单测覆盖该拒绝。 [绑定连接准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [平台与协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Gemini 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini.rs)

| 场景 | 两种架构的静态预期 | 上游推理请求预期 |
| --- | --- | --- |
| 合成 API key，Gemini → Gemini | 网关建立并选择回环供应商连接后，选模按 `UnsupportedCli` 拒绝。此分支独立于 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Gemini → Responses | 当前 Windows 验收入口预期在创建连接时返回 `unsupported model connection method`。任务 6 的原生授权完成后，仍需按平台门槛和绑定协议合同补验实际拒绝阶段。 | 0 |
| 独立 `cli_local` | 当前注册表要求受审 Windows 制品。就绪后使用执行主机的独立 Gemini 配置补验，确认隔离与授权。 | 待取证 |

## 统一回归

双架构夹具由预登记入口 `acp_bound_windows_gemini` 读取。两个拒绝场景均预期在启动前结束，因此夹具未填写受审运行时。当前共有解析器会先返回 `missing reviewed runtime metadata`。任务 136 需接通无制品的连接与选模拒绝场景，所有可能启动适配器的场景仍须验证受审运行时。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/gemini.json) · [预登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/gemini_windows_tests.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_gemini_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_gemini -- --ignored --exact --nocapture
```

每个架构预期命中两项单测。共有接线完成后，集成入口预期精确命中一项，包含两个独立拒绝场景。待受审安装及私有启动就绪后，从正式聊天入口补验实际 `generateContent`/`streamGenerateContent`、两轮回复、原调用 ID 与结果回放、`thoughtSignature`、媒体与并行工具边界。再验证取消关闭上游流，错误来源和撤权后零新增推理请求。可参考已登记的 macOS Gemini 回环用例设计。 [对照夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/gemini.json)

两种架构均待记录实际 OS、Rust host、源码版本、运行时版本和摘要、命令与退出码、有效用例数、请求协议及脱敏认证布尔值。实测零推理请求时，协议和认证记为不适用。回环与获授权真实账户各自留存回执。

本轮完成静态核对和用例编写。Cargo 检查、编译、测试、红绿灯、Windows 原生回环及真实账户均未执行，实际执行用例数为 0，无运行回执。
