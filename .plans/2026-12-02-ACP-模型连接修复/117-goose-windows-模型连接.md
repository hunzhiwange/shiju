# 任务 117 · Goose · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：已编写双架构夹具和 Windows 驱动单元用例。共有提交 `20f8c0ed88` 已接通无制品的启动前拒绝，旧解析器阻塞已消除，连接及选模拒绝分支可独立待回归。前序 Windows 任务 33 仍缺双架构安全补丁制品，且其任务 53 的最终参数、技能与 MCP 隔离接线尚未完成，无法实施真实聊天正向用例。ChatGPT 本机授权待任务 6 原生取证，仅影响 ChatGPT 分支。

2026-12-03 接续静态核对：正式能力入口仍消费 Windows 安装合约，x64 两个来源均为 false，ARM64 为 pending；现有两项 Windows 驱动测试已覆盖 Chat 客户端协议及双来源拒绝，无需重复编写。ARM64 无制品夹具仅含 connection/selection 拒绝，已符合 `validate_prelaunch_rejections`；该路径不要求 `SHIJU_ACP_BOUND_RUNTIME_ROOT`。x64 仍需专用目录暂存固定原版 PE，核对发现与摘要后执行拒绝对照。两个原生架构的拒绝分支均待统一回归，不依赖安全补丁或任务 6 开放入口。

真实聊天的恢复输入：v1.57.0 Windows 模型锁、私有历史目录校验、MCP 选集替换与旧审批拒绝的受审补丁，x64/ARM64 PE 摘要及构建回执，以及前序任务 53 的安全启动接线。Darwin 补丁在非 Unix 历史目录校验拒绝，Linux 门禁仅在 Linux 受管模式启用，均不是等价 Windows 路径。任务 6 已编写授权实现及用例、状态待回归，但生产 Windows 登录门槛仍关闭；取得其原生授权证据后，ChatGPT 还需独立满足 Goose 平台和协议合同。

本轮按快速执行要求未运行红灯、绿灯、Cargo、单元测试和 Windows 实机，实际测试数为 0。恢复步骤、静态断点及补验命令见 [Windows 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/goose.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 33](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `goose` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/goose.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/goose.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/goose.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。观察受审 Provider 的 Chat 请求和明确授权的工具。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_goose` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_goose -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_goose -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
