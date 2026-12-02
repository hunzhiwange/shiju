# 任务 90 · PI · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：两种 GNU 架构的 Pi 托管修订均缺构建后完整 `managed_files` 摘要和适用于 Linux 的受审 RPC 文件、进程与网络隔离入口，生产绑定 Chat 正向链路及平台准入后的独立 ChatGPT 协议拒绝仍无法实施。协议合同单测可独立编写，已补齐，不能再将其本身列为阻塞。

2026-12-03 按 `do-task-plans-speed` 接续：核对前序任务 37 的正式 `Profile::Local` 发现、制品清单和原生探针，前序卡片已不存在；共享选模、授权与绑定验收入口已交付，不作为阻塞。现有 Pi 受限启动补丁仍只支持 Darwin arm64 的 `/usr/bin/sandbox-exec`，没有等价 Linux 受审隔离路径，不能用复制产物或上游入口摘要代替。未修改共享驱动或放宽能力。

独立推进：在现有 `skill_mounts/pi_tests.rs` 补写 Chat Bearer 正向/Responses-only 路由拒绝、来源门控和未受审绝对入口拒绝后无配置残留两项 GNU 双架构单测。原有双连接平台拒绝夹具与原生 `cli_local` 探针保留。上述分支待统一回归；补验使用 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_pi_`，预期 3 项，绑定入口命令仍见下文，预期精确 1 项。

所需输入：前序 Linux 安装/隔离交付两个 GNU 架构完整受审运行时、`managed_files` 摘要及 Linux 隔离启动入口，再补正式聊天两轮、工具同 ID 回放、取消和撤权接线与证据；真实账户分支另需获授权环境。本轮未运行 Cargo、测试或实机验收，执行测试数 0。任务仍缺实施输入，按公共规则保留已阻塞卡片。

提交 `9bdbf8a4a` 补齐双架构选模拒绝夹具、协议单测与前序原生探针断言。仅做静态核对，Cargo、单元测试、红绿灯与原生验收均未执行。现有拒绝与 `cli_local` 对照的回归条件见 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/pi.md)。补齐受审启动入口后复验两轮、原生工具同 ID 结果回放、取消、撤权和协议拒绝，并另行采集获授权账户回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 37](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `pi` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/pi.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/pi.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对当前 Agent 与引擎版本、私有 Provider 及工具结果。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_pi` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_pi -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_pi -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
