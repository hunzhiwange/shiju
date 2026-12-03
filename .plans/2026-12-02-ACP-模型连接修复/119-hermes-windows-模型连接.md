# 任务 119 · Hermes Agent · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：任务 35 尚缺双架构受审 Windows 运行时 ZIP、逐文件锁和私有启动隔离，ARM64 另缺兼容的原生终端依赖。任务 8 的无制品连接与选模拒绝接线已落地，相关分支独立待统一回归。ChatGPT 本机登录另待任务 6 原生回执，仅影响该分支。

本轮已补双架构拒绝夹具及独立驱动单测，未执行 Cargo、单测或原生验证。后续命令、实际待验分支和证据要求见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/hermes.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 35](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `hermes` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/hermes.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/hermes.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/hermes.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对私有 Home、Chat 工具和现有审批。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_hermes` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_hermes -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_hermes -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速续接

- 已复核任务 35 最新交付、双架构 `pending` 合同、正式选模/启动入口和既有单元测试。Windows 驱动已在任何中继配置写入前拒绝未受审启动，现有四项驱动用例与双架构夹具已覆盖当前可实施路径，不重复修改实现或增加测试。
- 旧 `missing reviewed runtime metadata` 解析阻塞已消除：共有入口接受仅含连接/选模拒绝的无制品卡片，无需运行时目录。供应商 Chat 选模拒绝和 ChatGPT 创建连接拒绝可独立统一回归；仍需在两个原生架构分别执行上方端到端命令及静态记录中的四项驱动用例。
- 正向连接仍缺实施输入：两架构完整受审 Hermes 运行时 ZIP、传递依赖及逐文件锁，ARM64 原生终端 wheel/固定构建输入，以及任务 35/53 的 Hermes 历史 DACL、HOME/缓存和受限进程接线。当前 Node 脚本安装增量、部分 wheel、GLM 专用目录或仿真均不能等价替代。详细入口及分支见持久静态记录。
- 任务 6 已写 Windows 授权适配与用例、状态待回归，生产登录门槛仍关闭；缺原生回执只影响 ChatGPT 分支，不阻断供应商 Chat 拒绝回归。
- 仍为已阻塞并保留本卡；已写齐的拒绝分支单独待回归。本轮未运行 Cargo、测试、打包或实机验收，实际执行用例数为 0；只提交本卡与 Hermes Windows 连接记录。
