# 任务 65 · Nova · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：任务 33 的 Nova 1.1.65 Linux v5 暂为候选。两个 GNU 架构仍缺正式受审入口、ACP 和 MCP 会话隔离及审批绑定，无法实施 `session_model` 正向链路。

2026-12-03 接续：已排除“前序卡片仍存在”和“v5 候选代码未交付”作为阻塞依据；任务 33 卡片虽已清理，当前 `Profile::Local`、无 Nova Linux driver 注册及前序证据仍确认正式宿主实现缺失。新增 Linux 来源选择正反边界、Messages/Responses 元数据对照及直接配置拒绝后无模型配置/环境残留单测。拒绝夹具、单测、原版 `cli_local` 对照和候选回环是可独立回归分支，均不应等待正向受管入口后再验证；具体输入见静态记录。正向分支仍待前序/任务 136 交付受审 Linux 安装与发现合同、实际入口摘要与参数、会话 ACP/MCP 隔离及当前权限/审批绑定，届时补写正向夹具。仅缺原生机与授权回执的分支记为待回归，不据此扩大本卡实施阻塞。本轮按 `do-task-plans-speed` 仅静态核对和编写测试，未运行 Cargo、测试或实机；保留本卡跟踪真实实施依赖。

提交 `a944def4c` 补齐双架构 API key 和 ChatGPT 选模拒绝夹具、Messages 协议单测及前序探针的当前错误断言。本轮仅静态核对，Cargo、红绿灯、单元测试和实机均未执行。制品、门控和补验入口见 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/nova.md)。前序交付后补验正式聊天的双轮、子代理、工具结果回放、取消和撤权，并取得 ChatGPT 协议拒绝和获授权账户回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 33](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `nova` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/nova.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/nova.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/nova.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Messages。核对受管 Messages 和子代理，保留现有签名与思考边界。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_nova` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_nova -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_nova -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
