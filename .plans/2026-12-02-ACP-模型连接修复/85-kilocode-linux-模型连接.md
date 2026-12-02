# 任务 85 · Kilocode · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：两种 GNU 架构的固定制品已有正式安装发现，绑定模型仍缺受审 Linux 启动隔离和网关接线。任务 136 或前序 Linux 隔离任务需先补齐该入口，才能实施绑定 Chat 正向场景并独立验证 ChatGPT 协议拒绝。

2026-12-03 接续：核对当前正式驱动、前序任务 29 交付与共享隔离变更，安装/发现不再构成阻塞。共享 `RestrictedStdioPaths` / `prepare_restricted_stdio` 已有 Unix socket 隔离入口；但当前 KiloCode v3 制品仍使用模型回环 HTTP 与指定端口 HTTP MCP，专用启动器仍限定 Darwin arm64，不能直接接入该网络隔离入口。仍缺匹配传输的双架构受审制品、私有配置/工作区隔离与生产 ACP 启动/取消/回收接线，由前序隔离任务或任务 136 提供；无可直接复用的等价正式入口。

本轮补写 `acp_linux_kilocode_rejects_managed_launch_before_executable_lookup`，覆盖受管路径形状、原生命令名及 ACP 参数组合在正式启动校验中拒绝，不依赖本机安装。双架构选模拒绝夹具和 Chat wire 测试已有，无需重复。可独立推进到统一回归的分支为平台选模拒绝、启动门控及 `cli_local` Chat 对照；绑定 Chat 正向和平台门控之后的 ChatGPT 协议拒绝仍待上述输入，保留已阻塞。本轮未运行 Cargo、测试或实机验收，实际测试数 0。依据与补验命令见静态记录。

已提交 `d0379104d`，包括双架构选模拒绝夹具、Chat 协议单测和脱敏静态记录。已静态核对制品清单、发现链和拒绝预期。Cargo、单元测试、红绿灯及实机均未执行，实际测试数为 0。现有选模拒绝和 `cli_local` 对照可按 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/kilocode.md) 独立回归。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 29](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `kilocode` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/kilocode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/kilocode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/kilocode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对 Chat Provider 导入和会话模型锁。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_kilocode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kilocode -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kilocode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
