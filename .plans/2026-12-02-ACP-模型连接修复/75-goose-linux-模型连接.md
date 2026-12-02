# 任务 75 · Goose · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：2026-12-03 接续核对后，两个 GNU 架构仍只有 Goose v1.57.0 官方 `cli_local` 正式制品。补丁候选仅有构建脚本，注册表 `discover_host: None`，运行时无 Goose `linux_driver`；缺双架构受审补丁制品身份、正式发现/启动合同和网关私有中继、Skill/MCP 宿主审批隔离接入。候选 ACP 测试宿主没有等价生产入口，绑定 `session_model` 正向链路仍无法实施，保留本卡。

可独立推进分支：前序 `f6455f9d48` 已交付固定版安装、发现和摘要校验；共享授权已消除旧统一拒绝。双架构绑定拒绝夹具、正式用例登记、Linux 本地来源及候选探针接线完整，均待统一回归，不再作为缺实现项。本轮补写 Linux 启动门控单测（两架构原版/候选/PATH 命令与模型锁参数均不能绕过）、本地工具当前完整授权单测，并补 `openai-responses` 客户端 Chat 协议对照。新增与既有单测共 5 项，尚未执行。

所缺输入：Linux 深度接入任务 23 提供两架构受审补丁制品及正式宿主发现/启动与隔离接入；共有驱动变更由任务 136 收口。普通 API key 或新增 ChatGPT 授权不能解除该实施阻塞。具备入口后再改 API key Chat 正向夹具，验两轮、工具回放、取消和撤权；ChatGPT 分支再补协议拒绝回执。已实现的拒绝、本地配置和候选对照均可先回归。本轮按 do-task-plans-speed 未运行 Cargo、测试或实机验收，运行数为零；补验命令及具体依据见静态记录。

提交 `3a2b9f70b` 补齐双架构 API key 与 ChatGPT 平台拒绝及零推理夹具、Chat 客户端协议单测，更新现有 Linux 探针的选模拒绝断言。仅做静态核对。Cargo、红绿灯、单元测试与实机未执行。制品、已有对照入口及补验命令见 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/goose.md)。前序受审入口具备后，补验正式聊天的两轮回复、批准工具与同 ID 结果回放、取消和撤权，并留存 ChatGPT 协议拒绝及获授权账户回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 23](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `goose` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/goose.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/goose.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/goose.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。观察受审 Provider 的 Chat 请求和明确授权的工具。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_goose` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_goose -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_goose -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
