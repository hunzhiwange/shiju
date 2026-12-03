# Amp ACP Windows 模型连接静态记录

| 原生 Rust host | 固定候选 | 受管安装合同 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `amp-acp@0.12.0` 与 `@sourcegraph/amp@0.0.1778732631-gc5875c` | `pending` |
| `aarch64-pc-windows-msvc` | 同版本 npm 双包 | `pending` |

前序任务 21 核对了两个 npm 归档和原版 JS 入口的摘要。当前合约缺两个架构各自受审的 Node、已打补丁的安装制品和入口摘要。前序候选补丁将 Worker 改为以固定 Node 路径启动，仍需接入 Windows 私有状态目录与进程隔离。正式 driver 在写入 Amp 状态和中继环境前明确拒绝，注册表保持关闭 `session_model` 与 `cli_local`。后续接线需复用宿主现有 DACL、重解析点校验和进程隔离。 [固定合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/amp-acp.json) · [前序制品及隔离记录](../../windows/amp-acp.md) · [Amp 启动驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs)

## 独立连接分支

共享提交 `5fe52fb082` 将旧聊天流对绑定连接的统一拒绝改为按适配器和协议校验。Windows 选模仍先检查正式模型来源能力。Amp 分派固定使用 Messages，受审 ThreadWorker 控制桥使用选定模型和会话私有令牌请求 `/v1/messages`。本卡单元用例固定 Messages 客户端线协议，覆盖 Messages 和 Responses 两种上游配置。 [选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [驱动分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [控制桥](../../../../../patches/acp-model-source/amp-acp/local.mjs)

| 分支 | 静态预期 |
| --- | --- |
| API key · Messages → Messages | 网关保存并选中连接，正式选择 `session_model` 时以 `UnsupportedCli` 拒绝，预期零推理请求。制品与私有启动接通后可单独验收此分支，无需 ChatGPT 登录 |
| ChatGPT GPT-6.1 Sol · Messages → Responses | 当前 Windows 网关在建立连接时返回 `unsupported model connection method`，预期零推理请求。本机授权与 Amp 准入具备后还需验证跨协议路由和工具语义。当前绑定准入传入空转换表，尚无该组合的放行依据 |
| `cli_local` | 当前 Windows 注册表关闭该来源，前序探针及驱动门禁用例覆盖静态预期。原生复验待执行 |

[ChatGPT 授权门槛](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [绑定协议准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/amp-acp.json) · [Windows 驱动用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp_windows_tests.rs)

## 统一回归

双架构夹具接入已登记的 `acp_bound_windows_amp_acp`。2026-12-03 复查当前共有解析器：`parse_card` 已允许非数字员工的无制品 `bound` 场景通过 `validate_prelaunch_rejections`，旧 `missing reviewed runtime metadata` 阻塞已消除，无需再等待任务 136 修改解析器。启动或成功场景仍须提供受审制品。现有连接与选模拒绝分支可独立进入统一回归，分别在两个原生 Windows 主机运行，集成入口各预期命中 1 项，包含两个独立拒绝分支。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_amp_acp_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_amp_acp -- --ignored --exact --nocapture
```

受审安装与隔离接通后，在正式聊天入口验收 API key Messages 的两轮回复、同一工具调用 ID 和结果回放、取消及撤权后零新增推理。补录两个实际 host、源码版本、Node 与运行时版本、制品摘要、命令、退出码、命中数与执行阶段。零请求分支的实际协议和上游认证记为不适用。正向分支仅记录实际协议、脱敏认证布尔值和受控回执。回环与获授权真实账户分别留证。

本轮未执行 Cargo、单元测试、红绿灯或原生验收，实际运行用例数为 0。双架构回环和真实账户回执均待采集。

2026-12-03 接续结论：当前 Windows 合约两架构仍为 `pending`，固定安装器仅支持 ZIP/PE 或 GLM 专用兼容入口；`AcpLaunchProfile::new_for_agent` 的 Windows 私有目录分支仍只接受 GLM，Amp 专用驱动仍在环境与状态发布前拒绝。前序任务 21 的受审 Node、双包依赖闭包、组合安装及 DACL/Worker 隔离缺口仍为正向连接的实施阻塞，不能以 PATH Node、npm shim 或其他智能体身份替代。已有三个 `windows_amp_acp_` 用例覆盖 Messages 分派、来源与技能门禁、拒绝前无环境和状态写入，无需重复编写。API key Messages 的拒绝回归不依赖 ChatGPT 登录；ChatGPT 分支另受任务 6 原生授权证据约束。本次仅更新静态结论，未执行 Cargo、测试或实机验收，运行用例数仍为 0。
