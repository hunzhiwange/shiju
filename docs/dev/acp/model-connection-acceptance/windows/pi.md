# Pi · Windows 模型连接

2026-12-03 静态复核。已补双架构连接夹具、驱动用例及正式网关探针的选模拒绝断言。x64 与 ARM64 各执行 0 项原生用例。Cargo 检查、编译、单元测试、红绿灯、回环和真实账户均待验证。

| 计划 Rust host | Node 22.22.3 候选 SHA-256 | 安装合同 |
| --- | --- | --- |
| `x86_64-pc-windows-msvc` | `780f44f2c53c108bae261ada21a525b4bfe733c020ac85e41bfe94479090ac9b` | `pending` |
| `aarch64-pc-windows-msvc` | `65044d409333b941086486545992141d1145198d7f0e0fc0c3bf62080fd8ee51` | `pending` |

两架构共用 pi-acp 0.0.22 和 Pi 0.73.1 的脚本候选。原版适配器入口为 `dist/index.js`，引擎入口为 `dist/cli.js`。合同固定了原包、脚本、补丁和分架构 Node 摘要。生产安装与发现仍缺一套能绑定原生 Node、补丁后适配器和同架构引擎及依赖树的受审入口，也缺相应的 Windows 进程隔离回执。候选元数据仅用于对照来料。 [双架构制品合同](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/pi.json) · [任务 48 静态记录](../../windows/pi.md)

共享提交 `5fe52fb082` 将旧聊天入口对 ACP 绑定连接的统一拒绝改为按受审模型来源和原生协议校验。Pi 的正式协议分派固定为 Chat，共有驱动把选定模型写入私有 `session-provider`，使用 `openai-completions` 与回环 `/v1/chat/completions`，供应商凭据留在网关，子进程使用会话中继令牌。现有 Windows 私有目录 DACL 和文件校验可用于这条链路，Windows 正式注册目前拒绝 `session_model` 与 `cli_local`。 [选模准入](../../../../../crates/libs/llm-runtime/src/acp/source_selection.rs) · [协议分派](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs) · [Pi 私有 Provider](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs)

- **原生供应商**。合成 API key 走 Chat → Chat，预期经正式网关保存并选中连接后，在选模阶段因 Windows 受审运行时缺失返回 `UnsupportedCli`，上游推理为零。此分支独立于 ChatGPT 授权。受审安装、发现和隔离通过后，以同 key 的 Chat 工具场景复验首轮原生 `read`、同一调用 ID 和工具结果回放、同会话续轮、取消断流和撤权后零新增请求。独立 `cli_local` 对照需在其门禁通过后使用隔离的原生配置。 [双架构夹具](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/windows/pi.json) · [Pi Chat 工具场景](../../../../../crates/vw-agent/tests/fixtures/acp-model-connections/macos/pi.json)
- **ChatGPT**。GPT-6.1 Sol 的上游为 Responses，当前 Windows 生产入口预期先在连接阶段拒绝，上游推理为零。任务 6 的本机授权证据独立采集。该授权与 Pi 受审安装具备后，再单独验证协议边界。当前绑定连接合同要求原生协议匹配，Pi 的 Chat 端点缺少绑定 ChatGPT 所需的原生 Responses 路由。 [本机授权入口](../../../../../crates/vw-agent/src/provider/connections/chatgpt.rs) · [绑定准入](../../../../../crates/libs/llm-runtime/src/prompt.rs)

## 统一回归

夹具对两架构均使用 `runtime: null`。当前公共入口已对非数字员工的缺制品夹具接入 `validate_prelaunch_rejections`，只允许选模与连接拒绝；Pi 两条分支均满足此限制，旧 `missing reviewed runtime metadata` 解析阻塞已消除。公共运行入口不会为这些场景要求运行时目录，已有双架构用例可独立进入统一回归，沿用上游零请求断言。受审运行时交付后，按正式发现入口和实际摘要补齐该字段，再验证正向 Chat 会话。 [公共夹具入口](../../../../../crates/vw-agent/tests/support/acp_bound.rs) · [Pi 门禁探针](../../../../../scripts/acp_windows/pi.py)

两种原生架构分别执行并记录 host、源码修订、实际制品身份、命令退出码、命中数及脱敏的协议和认证布尔值。前序探针在当前合同下预计检查门禁后报告 `pi_windows_node_entry_and_engine_not_bound`。单独记录回环和真实账户结果。

```powershell
rustc -vV
py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --test acp_pi_windows
py -3 -m unittest discover -s scripts/tests -p test_pi_windows_probe.py
py -3 scripts/verify_acp_windows.py --agent pi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_pi -- --ignored --exact --nocapture
```

绑定命令的后续目标为每个架构精确命中 1 项，包含两条独立连接分支。当前记录仅有协议、阶段和上游计数的预期，实际协议、认证和会话终态均待回执。

## 2026-12-03 实施边界复核

共享提交 `16d86e170a` 已接入固定 ZIP 中的 Node 加绝对脚本和 `node_modules/@scope` 路径校验，旧固定参数/路径限制已消除。当前合同仍要求引擎为 PE 并拒绝 `engine_version`，Pi 驱动仍要求空参数的适配器脚本入口，未对齐 Windows Node 加脚本启动和同一 Node 下的脚本引擎。双架构合同仍为 `pending`；未找到可直接替代的受审成套制品，不能开放正向 Chat 或 `cli_local`。 [当前 Windows 合同校验与发现](../../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)

任务 48 的 `60690d07fc` 已补 Windows 私有目录和独立用例，共享启动配置当前允许 GLM/Kimi，Pi 仍未获准；HOME/USERPROFILE 私有绑定及受限工具隔离仍需任务 48/53 交付。已有协议、门禁、私有目录和探针测试覆盖当前拒绝边界，本轮未重复添加测试。正向 Chat 所缺输入为两架构固定依赖树、补丁后适配器/引擎绑定及受限启动接口；ChatGPT 另外依赖任务 6 和绑定 Responses 的协议边界核验。 [私有路径用例](../../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/pi_windows_tests.rs) · [Windows 协议与门禁用例](../../../../../crates/libs/llm-runtime/tests/acp_pi_windows.rs)

两条负向分支实施完整、待统一回归，可独立于正向制品和真实账户推进。正向仍有实施缺口，任务 132 保留已阻塞。本轮仅静态核对并更新证据，未执行 Cargo、测试或实机验收；两架构有效原生用例数仍为 0，所有预期均未升级为实际回执。
