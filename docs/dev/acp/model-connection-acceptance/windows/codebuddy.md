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

测试入口已登记 `acp_bound_windows_codebuddy`。夹具覆盖连接与选模两个启动前拒绝阶段，所以省略运行时元数据。当前共有解析器 `parse_card` 已调用 `validate_prelaunch_rejections` 接受这两类无制品场景；旧 `missing reviewed runtime metadata` 解析阻塞已消除。执行器在无制品时无需运行时目录，仍通过真实网关执行连接与选模并核对上游零请求；启动场景继续要求受审制品。 [夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/codebuddy.json) · [测试入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Windows 驱动单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy_windows_tests.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib model_source::drivers::codebuddy::windows_tests::
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codebuddy -- --ignored --exact --nocapture
```

两种架构各预期命中 2 项驱动单测。现有共有接线下，各预期命中 1 项端到端用例，含两个独立拒绝场景。制品接入后经正式聊天入口补验 `POST /v1/chat/completions`、两轮续聊、`ToolSearch` 到 `DeferExecuteTool`、原工具调用 ID 与结果回放、取消和回收，以及错误来源和撤权后上游零新增请求。两种架构分别记录实际 OS、Rust host、源码版本、Node 与 CodeBuddy 版本、制品摘要、命令、退出码、有效用例数、请求协议、脱敏认证布尔值与已执行分支。零请求时将实际推理协议与认证记为不适用。回环和获授权真实账户分别取证。

本轮完成静态核对和用例编写。Cargo、单测、红绿灯、两种架构的 Windows 原生回环与真实账户验收均未执行。实际运行测试数为 0，退出码、协议与认证观测待取证。

## 2026-12-03 接续结论与所缺输入

- 已核对前序任务 32 的最新交付：固定补丁器的 UTF-8/LF 输出及对应独立单元测试已经写齐，但不提供生产 Node/npm 安装、完整依赖树或 Windows Shell 补丁。现有本卡双架构夹具与两项驱动用例已覆盖当前可实施的拒绝路径，不重复增加测试。供应商 Chat 连接与选模拒绝可独立于 ChatGPT 授权统一回归。
- 共享安装器工作区正在增加 `Reviewed.script`：支持 ZIP 中固定的 `node.exe`、受审 `.js`/`.mjs`/`.cjs` 和精确 argv，以及 scoped npm 文件路径。旧“只接受独立 EXE，完全没有 Node 路径”的断点已部分消除，不能继续以此概括。该分支尚不接受无扩展名的 `bin/codebuddy`；也未交付本 key 可消费的双架构完整 ZIP、固定 Node 版本及全依赖/补丁后摘要。将候选改名或绕过 launcher 需要新的受审输入及等价性证据，现有候选不能直接代入。该共享变更仍未提交，本卡不修改或提交它。
- 两架构正式合约仍为 `pending`。`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录入口仍只允许 `glm-acp-agent`，即使安装脚本支持落地，也不能直接声称本 key 的会话模型已接通。前序任务 32 与共享任务 53 仍需交付正式制品、CodeBuddy 原生 Shell 补丁输入、隔离启动与回收接线；ARM64 还需等效搜索和受限执行制品/证据。诊断握手、PE/ZIP 或 GLM 专用路径均不能替代这些输入。 [共享安装器](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [私有会话入口](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)
- 任务 6 已写 Windows 私有授权适配与单元用例，状态为待回归；生产 Windows 本机入口仍关闭，现有 ChatGPT 连接拒绝预期保持。其授权与原生回执只影响 ChatGPT 分支，不阻断供应商 Chat 的拒绝对照。

本卡仍为已阻塞：正向连接缺实施输入；现有拒绝分支与驱动用例单独待统一回归。本轮仅做源码、合约与文本差异核对，未运行 Cargo、测试或实机验收；实际执行用例数为 0，无新增运行回执。公共计划、共享实现及其他任务改动均保留。
