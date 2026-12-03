# 任务 131 · OpenClaw · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：正向会话仍缺两个 Windows 架构的完整受审 ZIP、固定 Node/脚本入口、私有启动目录和独占 Job Gateway 共享接线。状态目录保护与无制品启动前拒绝解析已交付，现有负向分支待统一回归。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 47](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `openclaw` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/openclaw.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/openclaw.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对会话配置、选集、私有中继和关闭路径。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_openclaw` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_openclaw -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_openclaw -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 实施与回归交接

- 已补双架构夹具、Windows 驱动合同用例和脱敏静态记录。API key 原生 Chat 场景独立于 ChatGPT 本机授权。两个 Windows 模型来源沿用现有门禁。
- 已核对任务 47 的候选合约、安装发现、进程隔离及正式协议。现有 Windows 入口只能在获得受审 ZIP 和 Node 启动身份核验后补接，状态目录与独占 Gateway 的隔离前置见静态记录。
- 本轮未运行 Cargo、单元测试、红绿灯或原生回执采集，实际执行用例数为 0。补验命令、预期命中数与两个架构的待验项见 [Windows OpenClaw 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/openclaw.md)。

## 2026-12-03 接续复核

- 已复核前序任务 47、当前生产驱动、平台注册、正式选模入口及已有独立测试。`aa946bfdf8` 已接入 Windows 状态树 DACL/重解析点保护并新增四例；`20f8c0ed88` 已接入无制品的连接/选模拒绝解析。这两项不再列为实施阻塞，原文历史缺口以本节及最新静态记录为准。
- 已有三个驱动合同用例、四个状态目录用例和双架构两个启动前拒绝场景覆盖可独立推进的分支，不重复修改测试或共有所有者文件。每个 Windows 原生目标的 `windows_openclaw_` 预期 7 项，`acp_bound_windows_openclaw -- --ignored --exact` 预期 1 项；命令沿用上文槽位入口。负向分支不依赖运行时 ZIP，直接交任务 136 回归。
- 任务 6 已完成 Windows 授权基础实施，状态待回归，但生产 `available_locally` 仍要求 Unix；本卡连接阶段拒绝保持适用，原生 API key 分支独立于该授权工作。
- 正向实施仍缺输入：两架构完整受审 ZIP、URL/摘要/逐文件清单及 Node 身份核验；共享所有者补齐 OpenClaw 的私有启动目录、固定 Node/脚本入口和 Job Object 独占 Gateway。当前 `profile.rs` 仅允许 GLM/Kimi，`gateway.rs` 仍拒绝非 Unix，驱动仍要求 `openclaw` 与 `["acp"]`，与候选入口不匹配。已评估候选 npm、PATH/npx、共享 Gateway，均不能等价满足受审与隔离合同，保留本卡 `已阻塞`。
- 本轮仅更新本卡与专属静态记录，不运行 Cargo、单元测试或实机验收；有效用例数为 0，验证留待统一执行。公共计划与其他任务保持不变。
