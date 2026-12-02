# 任务 95 · aionrs · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：Windows 深度接入任务 11 仍缺 x64 与 ARM64 受审桥接、引擎制品和宿主模型/文件/MCP 隔离传输协议，原生 Chat 与 cli_local 正向实施受阻。无制品拒绝分支已由共享提交 20f8c0ed88 接通，独立列为待回归，不再作为实施阻塞。ChatGPT 正向另待任务 6 的实际原生授权回执与生产入口开放。

已写入双架构独立夹具，分别断言 API key 原生 Chat 的正式选模拒绝和 ChatGPT 的连接拒绝，均要求零推理请求。详见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/aionrs.md)。本轮未执行 Cargo、测试和实机验收。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 11](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `aionrs` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/aionrs.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/aionrs.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对唯一 Chat Provider、辅助子请求和工具历史的模型锁。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_aionrs` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_aionrs -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_aionrs -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速接续

- 已核对共享提交 `20f8c0ed88`：`parse_card` 允许无 runtime 的连接/选模拒绝，`run_card` 可在独立临时 HOME/工作区运行场景，真实网关拒绝路径断言零推理请求。现有双架构四场景夹具已齐，无需修改任务 8/136 所有文件。该分支状态为待回归。
- 已核对任务 6：本机授权测试已写，Windows 生产门槛仍关闭，现有 ChatGPT 连接阶段拒绝继续有效。没有新原生授权回执。
- 已核对 Windows 深度接入任务 11 的最新交付和当前驱动：双架构合约仍为 `pending`；Windows 配置仍在写入前拒绝。共享 Linux 候选及 LPAC stdio/Job 无法提供受审 Windows 引擎协议。安装、部分受管变量与版本诊断的既有门禁测试归前序任务；本轮保留其工作区改动。
- 剩余实施输入：明确的 Windows 宿主模型/文件/MCP IPC 契约和固定引擎补丁、两架构受审桥与引擎 ZIP/摘要。任务 11/共享宿主所有者交付后，本卡再写真实会话正向夹具；另需 Windows x64、ARM64 原生回归环境。没有等价的已审 Windows 启动路径，不放宽门槛。
- 本轮仅修正文档与任务状态，无新增代码缺陷证据，不重复编写既有拒绝测试。未运行 Cargo、单元测试或实机验收，测试数 0；上方命令留统一回归。因正向实施仍缺输入，保留本卡。
