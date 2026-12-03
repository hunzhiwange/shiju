# DeepAgents · Windows 模型连接静态记录

| 原生 Rust host | Node.js 22.22.3 候选 ZIP SHA-256 | 生产安装合同 | 原生回执 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `6c8d54f635feff4df76c2ca80f45332eb2ff57d25226edce36592e51a177ee33` | `reviewed`（仅安装） | 待回归 |
| `aarch64-pc-windows-msvc` | `00be129a09e8872cd52d3bb8bba12412c5733d2224123a482a2dca4a6fbf2586` | `reviewed`（仅安装） | 待回归 |

两架构现已组装 `0.1.42-win-5f9b601ab785` 的实际固定 Node/JS 文件树和审计 ZIP，各含 4856 个文件、56 个 npm 归档组件，依赖锁 SRI 与输入/输出摘要已核对。正式安装消费官方固定归档，不运行 npm，不依赖未发布的本地 ZIP。`POST /desktop/acp-install/deepagents?report=true` 已有安装合同和探针断言，原生安装待回归；模型来源仍均为 false。 [制品和隔离记录](../../windows/deepagents.md) · [生产合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/deepagents.json)

共享提交 `5fe52fb082` 将旧 `stream_inner` 的统一拒绝改为按受审驱动和真实协议准入。现有 DeepAgents 驱动锁定 `openai:<id>` 与工作区，只向子进程提供私有回环中继令牌。受管补丁显式关闭 Responses API，实际客户端合同为流式 `POST /v1/chat/completions`。Windows 按受审制品判断模型来源能力，正式分派先验证启动资格，再选择路由和写入中继配置。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [正式分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [DeepAgents 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/deepagents.rs) · [受管补丁](../../../../../patches/acp-model-source/deepagents/apply.py)

| 场景 | 两架构静态预期 | 回环推理请求预期 |
| --- | --- | --- |
| API key，Chat → Chat | 网关建立并选中供应商连接后，在 `session_model` 选模阶段以 `UnsupportedCli` 拒绝。协议匹配，安装制品已具备，正向会话待专属隔离接线和原生回执。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前 Windows 生产入口在建立连接时返回 `unsupported model connection method`，受任务 6 的本机授权门槛约束。 | 0 |
| 独立 `cli_local` | 当前生产合同在启动前拒绝。安装已可准备，CLI-local 能力继续关闭，不能启动供应商本地配置。 | 待回归 |

任务 6 的登录回执仅影响 ChatGPT 分支。平台和登录门槛就绪后，当前绑定合同仍只接受原生协议匹配，预期在选模协议检查拒绝 Chat → Responses。两种架构的实际拒绝阶段仍待原生复验。 [本机登录门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [原生协议校验](../../../../../crates/libs/llm-runtime/src/prompt.rs)

共享 `a7638e51d` 的多固定归档入口已用于本 key。Windows 驱动现在把选定模型、工作区和当前绑定引用写入私有配置；固定 CLI 拒绝额外 argv、错误引用、工作区及非回环端点，保持二次启动的绝对 Node/JS 身份。普通 Job 不等价于 AppContainer。LPAC 当前不接收宿主私有环境，也没有 DeepAgents 只读运行树和受控模型通道；该实施缺口与双架构原生回执仍阻止模型、MCP 和技能能力发布，未放宽权限。

## 统一回归

预登记的 `acp_bound_windows_deepagents` 读取双架构夹具。当前夹具仍省略 `runtime`，只声明两个启动前结束的场景；安装制品准备并不要求拒绝夹具启动供应商进程。`20f8c0ed88` 已通过 `validate_prelaunch_rejections` 接入无制品的连接及选模拒绝场景；仅连接/选模阶段的拒绝可省略制品，所有会触发启动的用例仍要求受审制品。子进程在无 `runtime` 时跳过制品复制和发现，继续执行正式网关断言。旧解析器阻塞已消除，这两个拒绝分支待统一回归。独立 Windows 单测已接入，覆盖 Chat 协议分派与两种模型来源的能力和启动门槛。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/deepagents.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

在两种架构各自运行以下命令。第二条预期命中 3 项单测，第三条预期精确命中 1 项集成测试，其中包含两个独立拒绝场景。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_deepagents_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_deepagents -- --ignored --exact --nocapture
```

专属隔离接线和原生安装确认后，从正式聊天入口补验原生 Chat 两轮回复、同一工具 ID 与结果回放、取消关闭上游流、错误来源和撤权后零新增请求。分别记录 OS、Rust host、源码版本、制品版本和摘要、退出码、实际命中数、请求协议与认证布尔值。实测零请求时，协议与认证标为不适用。回环与获授权的真实账户回执分别留存。

本轮已完成双架构非执行制品组装、私有模型配置接线及用例编写。Cargo 检查、编译、单元测试、红绿灯、Windows 原生回环和真实账户验收均未执行，实际运行用例数为 0，无实际退出码、请求或认证回执。
