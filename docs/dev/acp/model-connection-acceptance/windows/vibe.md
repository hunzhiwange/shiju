# Mistral Vibe Windows 模型连接静态记录

| 原生 Rust host | Vibe 3.0.4 制品状态 | 当前生产门槛 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | 前序已固定官方便携 ZIP 和 wheel。ZIP 入口为 `vibe-acp.exe`，入口 SHA-256 为 `5c6202629e6fca6a21217c0a895021b9d9684b0514c618414b84f68ec47083d8` | 合约仍为 `pending`。缺受审安装与发现、Windows 会话绑定补丁和私有启动回执 |
| `aarch64-pc-windows-msvc` | 前序已固定源码归档，SHA-256 为 `057293313217573d6138724586cbcff329e5e803b99ef59375db1c08438d4f9b` | 合约仍为 `pending`。缺含原生 ARM64 引擎和完整 Windows 依赖的受审制品 |

任务 34 的合约将候选和源码固定到 `338ad4bf0f73c4dd879d667cf7ab011555ae1751`。x64 的原版 ZIP 含空格路径和 PE DLL 引擎，当前受管安装合约仍待接纳。会话绑定补丁还依赖 Unix 文件接口，宿主的 Windows 私有配置创建目前只支持 GLM。两架构的 `session_model` 和 `cli_local` 均维持关闭。 [制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/vibe.json) · [任务 34 安装与隔离记录](../../windows/vibe.md) · [私有启动配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

## 连接对照

共享提交 `5fe52fb082` 将绑定连接的统一拒绝改为按来源和协议准入。共享提交 `0533fba1da` 统一 Vibe 选模与启动的协议判断。生产选模先检查 `session_model` 能力，Windows 的启动分派也先核验受审制品。Windows 单测覆盖双来源门槛、未受审入口拒绝和按模型分派。 [选模入口](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [生产驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Vibe 单测](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vibe_tests.rs)

| 独立场景 | 当前静态预期 |
| --- | --- |
| API key · Chat、Responses、Messages 各自使用同协议 | 网关建立并选择合成供应商连接后，正式选模以 `UnsupportedCli` 拒绝，上游推理请求为零 |
| API key · Chat → Gemini | 先命中 Windows 选模门槛。Vibe 将 Google 模型映射为 Chat，现有绑定准入要求原生协议，Gemini 上游会因协议不匹配被拒绝。该后续拒绝待原生回归 |
| ChatGPT · GPT-6.1 Sol · Responses → Responses | Windows 生产网关当前在连接建立阶段返回 `unsupported model connection method`，预期上游推理请求为零。任务 6 的原生授权只影响此分支 |
| 原生 `cli_local` | 两架构均关闭。受审启动交付后，用 Vibe 自有私有配置验证隔离 |

ChatGPT 可用后仍须检查模型温度能力。合成 GPT-6.1 Sol 型录未声明该能力，若达到 Vibe 配置阶段，预期按既有温度要求拒绝。候选配置将主模型、压缩、标题和智能审批绑定到同一模型及私有中继，辅助请求的实际路由待验。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/vibe.json) · [Vibe 配置](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/vibe.rs) · [ChatGPT 本机门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs)

## 统一回归

`acp_bound_windows_vibe` 已在共用入口登记。共享提交 `20f8c0ed88` 已让共用解析器通过 `validate_prelaunch_rejections` 接纳缺受审运行时的连接及选模拒绝场景；会话阶段和正向用例仍须提供受审制品。当前双架构夹具各有 5 个独立场景（4 个选模拒绝、1 个连接拒绝），均符合这一路径，旧的 `missing reviewed runtime metadata` 解析阻塞已消除。此处是静态核对，尚无运行回执。 [登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共用解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

分别在两种原生 Windows 宿主核对 Rust host，现有拒绝夹具可独立纳入统一回归，无需提供 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 或等待 Vibe 安装、ChatGPT 本机授权。定向集成入口每架构预期命中 1 项，按阶段记录脱敏的 `acp-bound-result`。无推理请求时，实际请求协议与认证布尔值均记为不适用。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_windows_vibe_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vibe -- --ignored --exact --nocapture
```

前序任务交付受审运行时与隔离后，复用私有 DACL、重解析点检查与进程隔离，从正式聊天入口先验合法的本协议连接。记录运行版本、摘要和退出码，核对两轮回复、同一工具 ID 与结果回放、辅助模型、取消、撤权和错误来源下游零请求。ChatGPT 在独立的本机授权交付后再验。分别采集回环回执与授权真实账户回执。 [Darwin 正向夹具参考](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/vibe.json)

本轮执行用例数为 0。Cargo、单测、红灯、绿灯和实机验收均未执行。两个架构的运行退出码、实测协议、认证布尔值、回环结果和真实账户结果待采集。

## 2026-12-03 接续核对

核对正式 `source_selection`、`drivers::capabilities`、`drivers::configure` 和 Vibe 协议分派后，未发现本卡可独立修复的新增缺陷。现有 `acp_windows_vibe_pending_runtime_blocks_both_model_sources` 已覆盖双来源门槛与未受审入口拒绝，`acp_windows_vibe_dispatches_wire_protocol_by_selected_model` 已覆盖按模型分派；本轮不重复添加同义单测。前序任务 34 已补齐 wheel 的 LF 补丁输入检查及独立单测，但这不交付可运行的 Windows 会话绑定制品。

当前共享 `windows.rs` 的脚本入口接线仍不支持 Vibe 的内部空格归档路径及 `.pyd` 引擎；`profile.rs::new_for_agent` 的 Windows 私有配置仍仅允许 GLM。这些共享工作归前序任务 53，不在本卡改写。x64 官方冻结 ZIP 无法直接应用当前源码绑定补丁，wheel 路线仍缺固定 Python/uv、受审依赖和 Windows 所有者/DACL/文件身份绑定。ARM64 仍仅有源码归档，缺原生引擎及完整 Windows 依赖的受审制品，不能用 x64 仿真替代原生证据。

因此任务 118 保留已阻塞，仅阻塞真实正向会话实施。可独立推进的双架构拒绝回归已写齐，等待统一执行；供应商同协议正向分支等待任务 34/53 的每架构受审运行时与私有启动交付，不依赖 ChatGPT 登录。ChatGPT 正向分支另需任务 6 的获授权 Windows 本机凭据，并继续检查温度能力。恢复时先核对合约从 `pending` 变为受审交付，再更新运行时夹具和正向期望，不提前放开能力。

本轮仅更新静态证据；执行用例数 0，未运行 Cargo、测试或实机验收，无实际退出码。
