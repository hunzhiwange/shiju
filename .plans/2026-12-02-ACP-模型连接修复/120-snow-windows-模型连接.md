# 任务 120 · Snow CLI · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：两架构 Snow Windows 候选仍为 `pending`，成功会话仍缺任务 53 的固定 Node/npm 全依赖受审制品、Snow 启动配置与原生条件。共有无 runtime 拒绝解析已接通，旧解析器阻塞消除；现有双架构五分支拒绝夹具完整，独立待统一回归。ChatGPT 正向入口仍受任务 6 的生产 Windows 授权门槛限制。见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/snow.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 36](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `snow` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/snow.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/snow.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/snow.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 按配置选择。确认配置协议与 SDK 选择和实际中继相符。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_snow` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_snow -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_snow -- --ignored --exact`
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

- 已核对正式入口：`parse_card` 对无 runtime 的 bound 用例调用 `validate_prelaunch_rejections`；子进程不再强制 runtime，继续使用真实网关 `suite::run`。Snow 双架构各五个 case 均为 connection/selection 拒绝，原“missing reviewed runtime metadata”不再是实施阻塞。不重复修改共有入口或添加同义用例。
- 可独立推进的分支：两架构分别运行上方 `acp_bound_windows_snow`，每架构预期 1 项、包含四协议选模拒绝与 ChatGPT 连接拒绝，断言零推理请求。这部分实现已齐，状态为待回归，不依赖 Snow 安装。当前不是成功启动或真实账户回执。
- 仍缺的输入：任务 53 的两架构固定 Node、Snow npm 完整依赖图与安装文件摘要、补丁后入口、私有 DACL/重解析点/Job 隔离下的正式安装发现，以及 Snow 的 Windows 私有配置目录接线。共享区已增加 Node ZIP 脚本身份校验，不能继续称通用启动身份完全缺失；Snow 合约仍 pending、Windows profile 仍只允许 GLM，因此现阶段不能安全开启来源或编写可信的成功 runtime 元数据。候选 npm 归档和 PATH 安装不能等价替代受审布局。
- ChatGPT 分支：任务 6 已有本机私有凭据与隔离单元用例，生产 `available_locally` 仍维持 Unix 门槛；本卡保留连接拒绝预期。正向分支另缺前序生产入口开放与公共授权夹具接线，以及获授权的原生 Windows 条件。
- 现有 Snow 协议、temperature、私有配置与撤权单元用例已覆盖共有逻辑。本轮只更新本卡与证据，不改共享文件，不运行 Cargo、单元测试、原生探针或实机验收；实际运行数为 0，无新退出码。保留任务卡待制品交付，验证统一执行。
