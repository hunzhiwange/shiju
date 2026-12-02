# 任务 53 · aionrs · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：Linux 深度接入任务 6 仍缺双架构受管桥接与引擎制品及安全隔离启动，正式 Chat 正向链路无法接入。共有解析入口已支持无制品的启动前拒绝，本卡原先依赖任务 8 或 136 放行解析的阻塞已消除。

已写入双架构 API key Chat 与 ChatGPT Responses 拒绝夹具；2026-12-03 重查正式注册、共有解析及选模路由后，该独立分支实施完整，状态为待回归，无需受管制品或运行时目录。当前生产门控、协议基线及正向用例缺口见 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/aionrs.md)。本轮不改共有所有者文件，不重复编写已有用例；未运行 Cargo、测试或实机验收，原生回执、有效测试数及退出码均待统一回归。

正向实施仍需前序提供：GNU x64、ARM64 对应桥接和引擎的固定版本、摘要与正式安装合同；支持回环 HTTP、私有可写状态、工作区与只读技能视图的引擎隔离启动，以及独立只读且无网络的 MCP 子进程边界。现有 Bubblewrap 的 Unix 套接字与空只读工作区不能等价承载该合同。解阻后补原生 Chat 两轮、工具 ID 回放、辅助请求模型锁、取消撤权及 `cli_local`；ChatGPT Responses 是否改为协议拒绝须按实际 Linux wire 核定。真实账户验证另需获授权环境。不得把当前平台拒绝回执当作上述正向能力完成。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 6](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `aionrs` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/aionrs.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/aionrs.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对唯一 Chat Provider、辅助子请求和工具历史的模型锁。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_aionrs` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_aionrs -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_aionrs -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
