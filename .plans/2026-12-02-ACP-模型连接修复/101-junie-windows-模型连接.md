# 任务 101 · Junie · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

阻塞原因：Windows 深度接入任务 17/53 仍缺 Junie 的同端口模型和 MCP 桥及受控文件通道，属于实施缺口。当前公共验收暂存根已接私有 DACL，排除旧阻塞；ChatGPT 本机授权实现已写，生产开放仍待任务 6 的双架构回执。

本卡已写入双架构正式入口夹具、平台门控与协议单元用例。API key 选模与 ChatGPT 连接阶段分别断言拒绝和上游零推理请求。未运行 Cargo、单元测试或 Windows 实机验收，红绿灯和原生回执待统一回归。补验命令及证据见 [Junie Windows 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/junie.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 17](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `junie` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/junie.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/junie.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/junie.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对官方配置接受的 Provider、ACP 启动参数和模式。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_junie` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_junie -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_junie -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速接续记录

- 按 `do-task-plans-speed` 只实施与编写测试，未运行 Cargo、测试或实机验收。公共暂存 `copy_runtime` 已接受保护 DACL 及私有目录断言；该共享工作区变更由所有者提交，本卡不占用共有文件。
- 修正原启动拒绝测试的前置失败：`AcpLaunchProfile::new` 当前在 Windows 因非 GLM 私有目录门槛拒绝，旧用例无法触达 Junie 驱动。先断言 Junie 构造拒绝，再用已有 GLM DACL 构造器建立单元夹具触达独立门槛，核对不写凭据、不改命令/环境、释放后目录回收。生产门槛不变。
- 两个来源补正式来源准入与安装器启动拒绝；新增原生 Chat 端点和 Bearer 合同、Responses 转换拒绝对照。该协议正向只证明路由选择，未声称 Junie 会话可用。
- 可独立推进：双架构 API key 选模拒绝、ChatGPT 连接拒绝和协议单元回归，命令见上文及持久记录。API key 不依赖任务 6，现有夹具保持两阶段上游零推理断言。
- 仍缺输入：任务 53 的 Windows 受控单端口/文件通道与生命周期 API，任务 17 基于其提供的 Junie 模型/MCP 桥及私有配置接线。现有离线 LPAC、Linux Unix relay、原版诊断均不能替代该安全合同。正向两轮、工具 ID 回放、取消和撤权及 cli_local 实施仍阻塞，故保留本卡；已写的拒绝用例待统一回归。ChatGPT 另需任务 6 原生 x64/ARM64 授权回执及生产开放。
- 仅运行修改文件 rustfmt 和文本差异检查；实际测试数为 0，未产生红绿灯或原生成功证据。
