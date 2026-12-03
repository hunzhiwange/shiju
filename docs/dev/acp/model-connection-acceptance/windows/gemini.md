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

## 2026-12-03 续办核对

上文两项历史阻塞已消除：共享提交 `16d86e170a` 提供 ZIP 内固定 Node/JS 运行树、npm scope 路径校验及绝对脚本参数身份；`20f8c0ed88` 已接通无制品的启动前拒绝。当前 `parse_card` 调用 `validate_prelaunch_rejections`，仅允许无制品卡片断言 `connection`/`selection` 拒绝。故上文“共有解析器会先返回 missing reviewed runtime metadata”和“任务 136 需接通”不再适用。两个拒绝场景可独立统一回归，无需等待任务 41 或真实 ChatGPT 登录；所有可能启动适配器的场景继续要求受审制品。

当前两架构 Gemini 合约仍为 `pending`。工作区新增的 `candidate.packaging` 是候选描述，并非可消费的 `reviewed` 合约。任务 41 仍需交付双架构受审原版/受管 ZIP、完整运行树和补丁身份，以及 Gemini 专属生产启动适配。现有 `gemini::configure` 仍限定 `gemini` basename，在 Windows 使用 `/etc` 管理员设置路径；`ensure_private_history` 对非 Unix 明确拒绝；`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录仍仅对 GLM 开放。旧“共享层不支持 Node/npm”原因应由这些具体制品与适配缺口取代。共有文件按职责交任务 41/136 收口，本卡不提前开放能力。私有原版 Node/JS 探针只能辅助取证，不能替代正式网关安装、发现与启动。

现有两项 Windows 单测已覆盖 Gemini 原生路由、Responses 转换拒绝及两种模型来源门槛；双架构拒绝夹具已写齐，无需重复测试代码。ChatGPT 的 `available_locally` 在 Windows 生产环境仍关闭，仅单元测试夹具例外。任务 6 已实施待原生授权回归，当前 `connection` 拒绝预期继续成立。

拒绝分支待回归：直接使用上方槽位命令，每架构预期单测 2 项、集成 1 项。真实 Gemini 原生连接、`cli_local` 与会话续轮仍因任务 41 制品和专属接线缺失而已阻塞；取得受审输入后再补实际协议、私有历史与管理员策略对照。

本轮仅静态核对并更新交接证据，复用已有用例。Cargo 检查、编译、测试、红绿灯、Windows 原生回环及真实账户均未执行，实际执行用例数为 0，无运行回执。
