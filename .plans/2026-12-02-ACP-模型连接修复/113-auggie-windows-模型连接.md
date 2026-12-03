# 任务 113 · Auggie CLI · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：任务 29 的双架构合约仍为 `pending`，缺受审 Node 与补丁包树、Windows 私有启动租约和进程隔离，原生 Chat 正向分支无法实施。共享提交 `20f8c0ed88` 已接通无制品的启动前拒绝场景，旧解析器阻塞已消除；现有双架构夹具和五项 Windows 单测覆盖可独立推进分支，均待统一回归。任务 6 的本机登录只影响 ChatGPT 分支。

已补双架构拒绝夹具、协议与模型来源门控用例和[脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/auggie.md)。本轮未运行 Cargo、单测、红绿灯或实机验收，补验命令见静态记录。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 29](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `auggie` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/auggie.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/auggie.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/auggie.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对已审平台制品与私有工作目录实际出站请求。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_auggie` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_auggie -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_auggie -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续核对

- 状态仍为已阻塞，仅指正向实施缺口；启动前拒绝分支为待回归。未将缺少实测回执等同于实现受阻。
- 当前双架构 Windows 合同仍为 `pending`，只有 npm/可选 PTY 候选摘要，没有受审原生 Node、补丁包树和可发现命令。`windows_acp_model_sources` 仍返回双来源关闭；`profile.rs::new_for_agent` 的 Windows 私有租约仍仅允许 GLM，进程启动也未接入 Auggie Windows 受限执行路径。Linux 正在修改的 Auggie 实现不构成 Windows 等价路径，本卡未改动它们。
- 共享提交 `20f8c0ed88` 的 `parse_card` 已允许无运行时的 Bound 夹具通过 `validate_prelaunch_rejections`；仅连接/选模拒绝可省略制品，启动和正向场景继续要求受审元数据。现有 `acp_bound_windows_auggie` 双架构夹具已有 API key 的选模拒绝与 ChatGPT 的连接拒绝；`auggie_windows_tests.rs` 已有协议、双来源门控和三项历史目录用例，无需重复新增。
- 可独立推进：在统一回归时分别执行静态记录中的两个槽位命令，核对端到端命中 1 项且两个拒绝场景上游均零请求。任务 6 的 Windows 测试专用登录路径不改变当前非 Unix 正式端到端连接拒绝预期。
- 所缺输入：前序任务 29/共享任务 53 提供有适用授权的双架构 Node 与补丁包树审查产物、受审安装发现入口、Windows 私有启动租约及进程隔离接线；之后实施并验收 Chat 正向分支。获授权本机登录仅影响后续 ChatGPT 分支，不能替代运行时与隔离条件。
- 本轮仅静态核对及证据更新，未运行 Cargo、单测或实机验收；实际测试数为 0。补验命令沿用证据文档，验证留待统一执行。
