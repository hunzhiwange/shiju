# 任务 98 · VT Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：仍缺受审的 Windows 隔离启动、请求绑定模型/MCP 桥和补丁制品，ARM64 另缺原生可执行文件。共有入口已支持 ARM64 无制品拒绝及 x64 私有 DACL 暂存，现有拒绝分支待统一回归。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 14](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `vtcode` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/vtcode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/vtcode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对目标平台专属中继和模型目录，工具对照沿既有审批。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_vtcode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vtcode -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vtcode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

本轮已编写双架构独立夹具，覆盖 API key 原生 Chat 的选模门槛与 ChatGPT 的连接门槛。已核对正式驱动、选模路由和前序制品合约。共享提交 `20f8c0ed88` 已补齐无制品启动前拒绝解析及 Windows 私有 DACL 暂存，旧入口阻塞已消除。现有双架构拒绝分支可独立统一回归；正向链路仍待 Windows 前序任务补齐制品及请求绑定隔离中继。真实账户与原生正向回环仍待验。未运行 Cargo、单元测试或原生验收。 [脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/vtcode.md)

## 2026-12-03 按 do-task-plans-speed 续接

- 已复核任务 14、正式合约、驱动、分派、请求目录和共有入口。x64 官方原包仍关闭两个来源，ARM64 仍 pending；任务 53 的受审 Windows 补丁制品、请求绑定模型/MCP 桥及技能投影尚未交付，没有满足当前隔离门槛的等价启动路径。
- 新增 2 项独立 Windows 驱动单测：双来源在模型解析前准确拒绝，Chat / Responses 上游不改变 VT Code Chat wire；加强已有拒绝单测的命令、参数、环境、状态无写入及请求目录回收断言。未修改共有驱动和其他任务所有文件。
- 独立可推进的 x64 安装后选模拒绝、ARM64 无制品选模拒绝及两架构 ChatGPT 连接拒绝均待回归，不再等待任务 8 / 136 接线。正向连接仍需任务 14 / 53 提供固定版本双架构补丁 ZIP、入口摘要、构建来源及上述 Windows 桥和技能投影；ChatGPT 正向另需任务 6 本机授权。因仍缺实施输入，整卡保留已阻塞和编号文件。
- 本轮不运行 Cargo、测试、打包或实机验收。单测补验命令：`py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_vtcode_ -- --nocapture`，预期 3 项；上方网关命令每架构预期 1 项，含两个拒绝分支。实际测试数 0，退出码和原生回执待统一采集。
