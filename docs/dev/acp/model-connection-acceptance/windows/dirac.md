# Dirac Windows 模型连接静态记录

2026-12-03 接续核对源码和固定制品合约。红灯、绿灯、Cargo、单元测试和 Windows 原生验收均未运行，实际测试数为 0。实际 Rust host、Node 与 Dirac 版本、制品摘要、退出码、请求协议及认证布尔值均待采集。

| 原生 Rust host | 候选搜索助手 PE | 合约中的入口 SHA-256 | 受管安装 |
| --- | --- | --- | --- |
| `x86_64-pc-windows-msvc` | `0x8664` | `5075519d24e22733aacdddd218c7023fc94c49150397e1eda5c4f6b866c3174e` | `pending` |
| `aarch64-pc-windows-msvc` | `0xaa64` | `30edcf8f185ee0c5e0b47d0b13203a20444fd92bee2b852456c8d74ace60356f` | `pending` |

两架构共用 `dirac-cli@0.5.24`、MCP SDK `1.32.2` 和候选补丁入口 `dist/shiju-dirac.mjs`，入口合约摘要为 `b651f12749c7aaebabd81d4e2a30b9404269a977f4471f6f37d85cc2c54784ee`。候选需要兼容的架构专用 Node、固定依赖树和受审 Windows 启动入口。正式安装目前要求独立 ZIP 和原生 EXE。前序任务 26 记录了制品缺口及共享安装与隔离接线要求。 [固定制品合约](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/dirac.json) · [前序 Windows 记录](../../windows/dirac.md)

## 连接对照

共享修复 `5fe52fb082` 将旧流入口对 ACP 绑定连接的统一拒绝改为按来源和实际协议准入。Dirac 的 Windows 协议分派固定为 Chat Completions。驱动要求正式入口及 `--acp`，核验私有回环后才配置 Provider 环境，使用带 DACL 和重解析点防护的私有状态目录。Windows 启动配置当前仅对 GLM 开启。Dirac 仍需要受审入口、私有启动配置和进程回收证据。启动配置析构会撤销中继令牌，实际取消和进程退出待原生取证。 [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Dirac 驱动](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dirac.rs) · [启动配置生命周期](../../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs)

| 分支 | 静态预期 |
| --- | --- |
| 原生供应商 API key，Chat → Chat | 网关保存并选中回环供应商连接，正式选模因 `UnsupportedCli` 拒绝，预期上游推理请求为零。可独立于 ChatGPT 授权补验。 |
| ChatGPT GPT-6.1 Sol，Chat → Responses | 当前生产 Windows 网关在建立连接时返回 `unsupported model connection method`，预期上游推理请求为零。任务 6 已写入 Windows 私有授权适配与用例，尚待原生双架构回执，生产入口仍关闭；开放后仍需复核平台来源门槛。当前绑定合同要求匹配的原生协议，Chat → Responses 在该合同下不适用，实际协议拒绝待验。 |
| `cli_local` | 当前生产合约关闭该来源。待满足受管安装与隔离条件后，使用 Dirac 自有私有配置另验。 |

[正式选模](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [供应商连接入口](../../../../../crates/vw-agent/src/provider/connections.rs) · [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/dirac.json) · [Windows 驱动单元用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/dirac_windows_tests.rs)

## 统一回归

双架构夹具沿用已登记的 `acp_bound_windows_dirac`。当前共有解析器 `parse_card` 已通过 `validate_prelaunch_rejections` 允许连接及选模阶段拒绝场景省略制品，实际启动场景继续要求受审制品。旧 `missing reviewed runtime metadata` 解析阻塞已消除，本卡两架构夹具均仅包含这两类拒绝，无需补写重复用例。统一回归时，两个原生架构各预期命中 1 项端到端用例，覆盖两个独立拒绝分支。Windows 驱动测试过滤条件预期各命中 4 项。 [已登记入口](../../../../../crates/vw-agent/tests/model_connections_end_to_end.rs) · [共有解析器](../../../../../crates/vw-agent/tests/support/acp_bound.rs)

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_dirac_
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_dirac -- --ignored --exact --nocapture
```

受审制品与隔离启动交付后，分别在两个原生架构经正式聊天入口验收供应商 API key，核对流式 `POST /v1/chat/completions`、同一会话两轮、同一工具调用 ID 和结果回放、取消后进程回收及撤权后的零新增请求。补录源码版本、实际 host、Node 与 Dirac 版本、入口和搜索助手实测摘要、命令、退出码、有效用例数和脱敏结果。零请求场景的实际推理协议与认证记为不适用。回环与获授权账户分别留存回执。

## 接续结论与所缺输入

本卡拒绝分支与驱动用例已实施，独立留待统一回归。本轮未运行任何测试。正向 Chat 链路仍缺实施输入，而非仅缺验证：正式双架构合约仍为 `pending`，安装器没有可消费的受审 Node、固定依赖树与原生入口，`AcpLaunchProfile::new_for_agent` 的 Windows 私有启动仍仅允许 GLM。前序任务 26 与共享任务 53 需交付这两架构制品、完整文件摘要和会话隔离启动/子进程回收边界。候选 JS 与搜索助手摘要不能代替受审入口，npx 或自定义 EXE 也不满足正式校验。任务 26 卡片已清理，其当前交付以正式合约与 Windows 回执为准。ChatGPT 本机授权回归和生产开放单独由任务 6 负责，不阻塞供应商 Chat 拒绝分支。未修改其他任务文件、公共计划或共享代码。
