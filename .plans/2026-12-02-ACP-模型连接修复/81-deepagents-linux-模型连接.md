# 任务 81 · DeepAgents · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：两种 GNU 架构只有正式 v5 本地来源入口，v6 候选尚缺正式受审启动和网关隔离回执，无法实施正向绑定链路。

## 2026-12-03 接续核对

- 已重读前序提交 `681af0a854`、正式 v5 合同与 v6 `linux-contract.json`。正式安装、`cli_local` 和私有候选探针均已编写，不再作为实现缺口。当前生产 `supports_session_view_target` 仅允许 Darwin ARM64，Linux 无 DeepAgents session-model driver；显式指定 v5/v6 路径不能绕过 `validate_linux_session_model_target`。
- 新增 `acp_linux_deepagents_explicit_entry_cannot_bypass_session_model_gate`：裸命令、正式 v5 和私有 v6 路径，空参数与指定模型/工作区两组均应在入口核验前拒绝。新增 `acp_linux_deepagents_preserves_chat_wire_for_both_connection_protocols`：API key Chat 和 ChatGPT Responses 元数据都保持 Chat 客户端协议。沿用现有双架构夹具、能力与挂载门控用例，未改共有驱动或公共计划。
- 独立分支状态：v5 安装/本地来源、两类连接选模拒绝与零推理、v6 私有协议探针均为待回归；本轮未运行 Cargo、单元测试、红绿灯或实机，实际执行测试数为零。仅完成源码核对、修改文件格式化和差异检查。
- 保留已阻塞的具体范围：两种 GNU 架构正向 `session_model` 绑定。仍需前序任务 17 提供正式受审 v6 启动合同和入口/依赖身份核验、网关私有中继及宿主文件/工具隔离接线和原生回执；共有驱动接线归任务 136。私有 overlay/直接 ACP 回调不能替代正式网关路径，不能据此放开能力。本轮无验证授权，也不以缺验证本身作为实施阻塞原因。
- 统一回归：两种 GNU 主机各运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_deepagents_`（当前三项门控/协议用例，确认实际命中数）；绑定回环沿用下方精确过滤命令，各命中一项、包含两个连接场景；本地来源与候选探针沿用前序验收文档。正向绑定需受审入口交付后再补两轮、工具 ID/结果、取消、撤权和独立账户回执。

提交 `5e89b27cf` 补齐双架构 API key 与 ChatGPT 选模拒绝及零推理夹具，并补充 `cli_local` 与受管启动门控断言。仅核对源码、夹具与文档。Cargo、红绿灯、单元测试和实机均未执行。受审入口具备后按 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/deepagents.md) 补验两轮、工具 ID 和结果回放、取消、撤权及独立账户回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 17](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `deepagents` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/deepagents.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/deepagents.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/deepagents.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对宿主已审运行时、代理模型锁及取消。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_deepagents` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_deepagents -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_deepagents -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
