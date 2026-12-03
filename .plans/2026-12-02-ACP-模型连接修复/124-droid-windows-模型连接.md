# 任务 124 · Factory droid · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：Windows 原版制品已有固定安装合同，Droid 会话私有配置、生成参数校验和受限权限隔离仍缺受审接线。两种模型来源均依原合同关闭。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 40](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `droid` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/droid.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/droid.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/droid.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对固定二进制、私有模型环境及现有权限模式。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_droid` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_droid -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_droid -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速执行交接

- 已提供双架构独立夹具，复用预登记入口。API key 原生 Chat 预期在选模阶段返回 `UnsupportedCli`。ChatGPT 预期在连接阶段拒绝，任务 6 仅影响此分支。已接入两项 Windows 单测，检查原生 Chat 协议分派与模型来源门槛。
- 共享提交 `20f8c0ed88` 已补共有暂存器的 Windows 私有 DACL 创建与回读断言，旧暂存阻塞已消除，执行待回归。原生正向分支仍需 Windows 受审启动边界，涉及共有驱动的改动由任务 136 收口。两种架构的待验命令、暂存缺口和脱敏记录要求见 [Windows Droid 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/droid.md)。
- 本轮实际运行 0 项。未执行 Cargo 检查、编译、单元测试、红绿灯、Windows 原生验收或真实账户验收。

## 2026-12-03 接续复核

- 已重读前序任务 40/53 的交付记录，核对正式来源合同、配置分配器、驱动、完整 argv 复核、受限启动与测试入口。基线 `d688d548df` 加共享工作区现状；宿主 `Darwin arm64`，未运行 Rust/Cargo 或任何测试。
- 原生 Chat 不依赖任务 6：双架构原版制品合同完整，但 Windows 私有配置分配仍只允许 GLM，Droid 生成参数尚无精确受审复核，受限 Droid 仍仅有 Darwin sandbox。所缺输入为前序 40/53 与任务 136 的 Windows 等效文件/子进程/出站边界、配置生命周期及原版 Airgap/BYOK 回执。不能通过放开来源开关或将 Job 回收视作权限隔离绕过。
- `cli_local` 可独立推进原生账户/配置隔离，仍缺相应受审启动边界；ChatGPT 另依赖任务 6 的 Windows 双架构本机授权回执，任务 6 已实施待回归但生产门槛关闭。如需 v2 PE，还须取得修改分发授权、双架构受审摘要与签名，不消费 Darwin/Linux 补丁冒充 Windows 交付。
- 旧暂存 DACL 实施阻塞已由 `20f8c0ed88` 消除；拒绝分支可在受审原版制品及对应 Windows 主机上独立回归。已有两项单测和双架构双场景夹具覆盖当前边界，不重复编写测试，不更改共有所有者文件。具体补验命令沿用证据文档。
- 整体保留已阻塞：正向链路仍缺受审实施，不能仅改为待回归。本轮仅更新本卡和静态证据，实际运行 0 项；Cargo、测试、实机与真实账户验收全部留待统一回归。
