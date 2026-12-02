# CodeBuddy · Windows 模型连接静态记录

| 原生 Rust host | CodeBuddy 2.179.3 候选 | 正式托管制品 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | Node 启动器、原生 ConPTY 与 Job Object、ripgrep、x64 供应商沙箱 | 待审核 |
| `aarch64-pc-windows-msvc` | 同一 Node 启动器、原生 ConPTY 与 Job Object，仍缺受审的 ARM64 搜索和受限执行方案 | 待审核 |

前序任务 32 固定的候选入口为 `node.exe <受管包>/bin/codebuddy --acp`，原始 `bin/codebuddy` 的 SHA-256 为 `c8f736a33584a55d9d4c4cf5ac9785f582c5025e384034c73fb4a840901f2907`。两种架构当前均进入 `Pending`，正式安装器缺少受审 Node/npm 包树的安装、发现与启动重验，驱动对两种模型来源均返回 `UnsupportedCli`。原版诊断入口可用于后续核对版本和握手。正式运行仍需复用私有目录 DACL、重解析点校验与进程隔离，并验证 Windows Shell 回调。 [前序制品与隔离记录](../../windows/codebuddy.md) · [双架构制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/codebuddy.json)

旧 `stream_inner` 对 ACP 绑定连接统一拒绝。当前正式选模先检查适配器的 `session_model` 能力，再检查绑定模型原生协议。CodeBuddy 客户端分派为 Chat。共用驱动在已审启动路径用私有回环 `/v1` 和会话中继令牌，固定主模型及快速、慢速和子代理模型，要求支持温度，设置输出上限，并关闭原生配置层。Windows 的辅助请求、模型选项与配置优先级仍待原生验证。 [选模准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [CodeBuddy 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs)

| 独立场景 | 两种架构的静态预期 | 预期上游推理请求 |
| --- | --- | --- |
| 合成供应商 API key，Chat → Chat | 网关创建并选中连接后，ACP 选模因无受审 Windows 制品返回 `UnsupportedCli`。无需 ChatGPT 登录。 | 0 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | Windows 创建连接时预期返回 `unsupported model connection method`。任务 6 的受权登录只影响此分支。即使登录可用，仍须通过 Windows 制品门槛。当前绑定准入要求原生协议匹配，协议拒绝留待该门槛通过后独立复核。 | 0 |
| `cli_local` | 当前受管启动门槛拒绝。待对应架构完成生产接入后，使用专用私有原生配置和已授权连接验收隔离。 | 待取证 |

## 统一回归

测试入口已登记 `acp_bound_windows_codebuddy`。夹具覆盖两个均发生于启动前的拒绝阶段，所以省略运行时元数据。当前共有解析器会先报 `missing reviewed runtime metadata`。任务 136 需接通无受审制品的 Windows 连接与选模拒绝用例，启动场景仍须使用受审制品。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/codebuddy.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy_windows_tests.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib model_source::drivers::codebuddy::windows_tests::
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codebuddy -- --ignored --exact --nocapture
```

两种架构各预期命中 2 项驱动单测。共有接线补齐后，各预期命中 1 项端到端用例，含两个独立拒绝场景。制品接入后经正式聊天入口补验 `POST /v1/chat/completions`、两轮续聊、`ToolSearch` 到 `DeferExecuteTool`、原工具调用 ID 与结果回放、取消和回收，以及错误来源和撤权后上游零新增请求。两种架构分别记录实际 OS、Rust host、源码版本、Node 与 CodeBuddy 版本、制品摘要、命令、退出码、有效用例数、请求协议、脱敏认证布尔值与已执行分支。零请求时将实际推理协议与认证记为不适用。回环和获授权真实账户分别取证。

本轮完成静态核对和用例编写。Cargo、单测、红绿灯、两种架构的 Windows 原生回环与真实账户验收均未执行。实际运行测试数为 0，退出码、协议与认证观测待取证。
