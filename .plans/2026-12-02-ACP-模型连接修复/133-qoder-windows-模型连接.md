# 任务 133 · Qoder CLI · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：任务 136 的暂存 DACL 已接通。生产仍缺双架构受审的 Windows Qoder 模型桥制品及其固定启动参数。现有桥仅支持 Darwin arm64，当前共享工作区的 Windows 会话私有目录已接入 GLM、Kimi，仍未接入 Qoder。共享 Windows Job 启动实现已存在；需要接通 Qoder 私有配置保护并核对原生 Qoder 及子进程的 Job 隔离后，才能补齐绑定 Chat 正向用例。独立 `cli_local` 仍需获授权的 Qoder 账户与两架构原生回执。ChatGPT 的本机授权夹具缺口仅影响 ChatGPT 分支。

提交 `2bd5651ae` 已补双架构拒绝夹具，两个受审安装制品仍与夹具一致。提交 `da593da31` 为专属探针补齐逐次拒绝后的会话回读。按快速执行约定，Cargo、单元测试、红绿灯和 Windows 实机验收实际执行 0 项。补验入口与阶段预期见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/qoder.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 49](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `qoder` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/qoder.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/qoder.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/qoder.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。先核实官方账号权益与 Custom Provider 私有配置支持。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_qoder` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qoder -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qoder -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续结论

- 既有安装、双架构拒绝夹具、两项 Rust 协议／门控测试及 Python 会话回读与篡改恢复测试已写齐，本轮不重复添加。受审 EXE 合约仍关闭两种模型来源；共享 Kimi DACL 分支未改变 Qoder 正式入口。
- 已排除缺安装器、缺共享 Job 启动代码；尚缺双架构 Windows 模型桥与完整受审运行时和固定参数，原版 Bun EXE 不含桥，Darwin 桥拒绝 Windows。Node bundle 候选尚未完成 Windows Node、bundle、rg.exe 与依赖闭包审查，无现成等价正式路径。共有接线由任务 136／Windows 任务 53 接续。
- 可独立推进：现有拒绝分支待统一回归；`cli_local` 的原版 EXE 分支待获授权的隔离 Qoder 账户、两种原生 Windows 主机及 ACP／权限／Job 回收回执。ChatGPT 本机授权只影响其分支，不能阻断 Chat API key 分支；共享 Chat → Responses 合同已存在，待平台准入后按当前合同验收。
- 整卡保留已阻塞，因为正向链路仍缺实施输入，尚非仅待验证。详细证据、所有者与补验命令见静态记录。本轮 Cargo、测试和实机验收均未执行，实际用例数 0。
