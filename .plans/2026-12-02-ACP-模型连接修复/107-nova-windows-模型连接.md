# 任务 107 · Nova · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：双架构均缺受审 Nova Windows 入口及会话扩展授权，供应商 Messages 正向分支无法实施。拒绝夹具共享解析接线已完成、待统一回归；ChatGPT 本机登录生产开放另待任务 6。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 23](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `nova` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/nova.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/nova.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/nova.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Messages。核对受管 Messages 和子代理，保留现有签名与思考边界。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_nova` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_nova -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_nova -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速实施记录

- 已补 x64 与 ARM64 独立夹具和 Windows 驱动单测。已选 API key 的 Messages 路径预期在选模阶段拒绝，ChatGPT 预期在建连接阶段拒绝，两者均要求零上游推理请求。
- 已静态核对任务 23 的 `pending` 合约、正式 Nova 驱动、协议分派和任务 8 的入口。当前共用解析器会在启动网关前返回 `missing reviewed runtime metadata`，由任务 136 接通无受审制品的 Windows 连接及选模拒绝场景。
- 红灯、绿灯、Cargo、单元测试、回环及原生验收均未执行，实际测试命中 0 项。接线后分别在两台原生 Windows 主机执行本卡绿灯命令及 `py -3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib windows_nova_`。
- 任务 23 交付两架构受审 Nova Node、固定依赖及会话隔离后，独立补供应商 Messages 两轮、工具 ID 回放、子代理、取消和撤权回执。任务 6 的本机登录仅影响 ChatGPT 分支。 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/nova.md)

## 2026-12-03 接续处理

- 已复核正式 Nova 驱动、独立 Windows 单测、双架构夹具、共享网关验收入口及前序任务 23。共享提交 `20f8c0ed88` 已允许无制品的连接／选模拒绝，旧 `missing reviewed runtime metadata` 阻塞已解除；上方快速实施记录中的解析器缺口为历史状态。
- 可独立推进的拒绝分支已实施完整，保持待回归：API key Messages 在选模拒绝；ChatGPT 在建连接拒绝，两者断言零推理请求。现有三个 Windows 驱动单测覆盖来源关闭、原生 Messages 协议与拒绝前零环境／配置写入，无需重复编写。使用本卡原有两条槽位命令在原生双架构统一回归。
- 任务 6 已实现 Windows 私有账户保护，但只在单元测试夹具开放；生产 `available_locally` 仍保持 Unix 门槛。因此保留当前 ChatGPT 拒绝预期。其后续原生授权回执仅影响 ChatGPT 分支，不阻断本卡拒绝对照。
- 正向 Messages 分支仍缺实施输入：双架构受审 Node 和完整固定 npm 依赖摘要、前序任务 53 的组合安装接线，以及供应商允许 Windows 会话扩展的依据或受支持方案。现有 ZIP／单文件 PE、GLM 专用 Node、Linux 会话投影均不能等价满足，任务 23 仍已阻塞；不绕过 `pending` 或发布未经兑现的能力。
- 保留本卡 `已阻塞`，明确仅正向实施受阻，拒绝分支待回归。本轮无新增业务代码或重复用例，仅更新本卡与持久证据；Cargo、单元测试、回环、实机验收均未执行，实际测试数 0。
