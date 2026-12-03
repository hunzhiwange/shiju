# 任务 53 · aionrs · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

2026-12-03 扩大前置范围后，已接通固定源码与四补丁的 Linux 专属安装/发现和只读 Chat 驱动，不再等待抽象的隔离启动前序。生产安装器复用正式 profile，在私有暂存中核对两个 ELF 的架构、摘要及完整源码/补丁组合后原子发布；桥接拒绝无绑定的 Linux 原生 fallback。新增启动前第二阶段 exec 锁，保留共享线程、网络和文件边界，未放宽权限。宿主写回、技能、外部 MCP 和索引仍按能力独立门控，不算作模型文本链路的前置阻塞。

只读绑定文本 Chat 的实施与独立测试已写齐；正式网关验收驱动已编写安装、发现、API key 连接与选模、两轮历史、取消及取消后续轮、撤权零请求流程。本轮不运行 Cargo、单元测试或原生验收。两架构 ELF 构建与实际回执均待统一回归，不能声明已通过。工具 ID 回放、辅助请求与恢复尚无正向证据；完整深度支持另行收口。

共有文件由共享所有者串行整合：[最小能力 patch](../../patches/acp-model-source/aionrs/linux-model-integration.patch) 仅停止公开 Linux aionrs 的 `cli_local`，对齐已拒绝 native fallback 的执行边界。现有共有路由已经预注册 aionrs 专属槽，无需修改 Kilo 入口。本轮保留并排除另一组 aionrs 写回候选，固定四补丁合同不包含它们。

可用制备物为 `target/acp-linux-candidates/aionrs-0.2.11-readonly-v1-verified/` 内的源码和摘要回执，未生成或伪报二进制。具体实现、能力边界、补丁顺序、准确回归命令见 [连接记录](../../docs/dev/acp/model-connection-acceptance/linux/aionrs.md)。原无安装的双架构拒绝夹具继续保留，安装后正向路径走 Linux 验收入口，避免填造共有夹具的 ELF 摘要。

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
