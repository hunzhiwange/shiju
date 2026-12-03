# 任务 102 · Harn · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：正向连接仍缺双架构受审 Harn 启动器和私有 stdio 宿主中继，ARM64 还缺已生成并核验的原生引擎；前序任务 18/53 的生产交付尚未齐备。共有解析器已支持无制品的启动前拒绝，两架构拒绝分支实施已齐，待统一回归。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 18](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `harn` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/harn.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/harn.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。检查受审 session_model 启动和私有 Provider 绑定。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_harn` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_harn -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_harn -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速执行记录

提交 `6654f752a` 增加双架构独立夹具和脱敏静态记录。两个分支分别断言 API key 原生 Chat 的选模拒绝、ChatGPT 本机连接拒绝及上游零推理请求。API key 分支独立于任务 6。生产能力门控保持关闭。

已静态核对正式安装合约、驱动、选模入口、夹具结构和文档链接。初次记录的共有解析器缺口已由提交 `20f8c0ed88` 消除：省略 `runtime` 时只允许非数字员工的连接/选模拒绝，启动或正向场景仍要求受审制品。复验命令及采证项见 [脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/harn.md)。

## 2026-12-03 接续核查

- 按 `do-task-plans-speed` 核对共享工作区，未运行 Cargo、测试、候选构建或实机验收。现有双架构夹具各含 API key 选模拒绝与 ChatGPT 建立连接拒绝；`windows_harn_rejects_managed_launch_before_writing_private_state` 已覆盖落盘前拒绝且不注入中继令牌，无需重复编写。
- 可独立推进的拒绝分支：共有入口已不要求 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，按原生架构选取夹具，分别运行两个独立子场景并断言上游零推理请求；本分支为待回归，尚无实际回执。API key 分支不依赖任务 6，也不依赖 Harn 启动制品。
- 正向分支仍为已阻塞：`windows/harn.json` 两架构仍是 `pending`，Windows 私有 launch profile 仅允许 GLM，Harn 驱动在写 provider/pipeline/state 前拒绝 Windows。前序提交 `621f710288` 已新增固定源码原生构建入口及 5 个候选测试方法，但仅生成引擎候选，不提供受审启动器、中继或生产合约。不得将候选当作受管制品。
- 所缺输入：任务 18/53 交付双架构受审启动器、补丁引擎及私有 stdio 宿主代理/目录隔离接线；执行候选构建和原生回归还需已授权的 x64/ARM64 Windows 标准用户环境及固定 Rust 1.99.1、MSVC/SDK/Git。ARM64 已有固定源码替代入口，当前缺实际原生构建及审查产物。ChatGPT 原生授权回执仍由任务 6 提供，仅阻断对应正向分支。
- 本卡保留为已阻塞；已写齐的拒绝分支留待统一回归，取得前序生产交付后再补真实 ACP 两轮、工具回放、取消及撤权的正向夹具，不新增伪正向支持。
