# 任务 60 · Harn · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

原因：获授权的最小切片（已批准文件读取及绑定 Chat）已接到正式模型分派、请求绑定和 ACP actor；引擎、安装及只读模型隔离审查表仍为空，当前保持原拒绝。代码与单测已写齐，等待两个 GNU 目标统一回归；写入、MCP 和恢复继续关闭。

已提交：`f26c89e14`，包含双架构拒绝夹具、Linux 单测及脱敏静态记录。

本轮未运行 Cargo、红灯、绿灯、单测或原生验收。已静态确认预登记用例、五项 Linux 单测、正式门控和候选协议。共有解析器已允许缺省 runtime 的启动前拒绝，Harn 双架构夹具符合该约束，不再等待任务 136 修改解析器。补验命令见下方及 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/harn.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 25](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `harn` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/harn.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/harn.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。检查受审 session_model 启动和私有 Provider 绑定。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_harn` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_harn -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_harn -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续复核

- 按本次指定的 `do-task-plans-speed` 执行，所有验证留待统一回归；未运行任何测试或实机探针。
- 已核对 `20f8c0ed88` 的共有解析器与正式网关拒绝路径：无 runtime 的负向夹具不需要 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，仅允许 connection/selection 拒绝并检查零上游推理请求。现有两架构 API key、ChatGPT 夹具及五项单测已写齐，无需重复实现。
- 前序任务 25 编号卡已清理，改按当前生产 profile、候选契约及前序交付记录核对。候选 launcher 摘要不能证明同架构引擎受审，工作区没有 `target/acp-linux-evidence`。正式正向实施仍缺两个 GNU 目标各自的受审引擎摘要、构建收据、入口发现、冷安装/失败重试及原生隔离回执；不可用 macOS 结果或候选直连替代。
- 可独立推进的负向分支：在两个原生 GNU 目标分别执行静态记录中的槽位单测（预期 5 项）和集成命令（预期 1 项，内含两个选模拒绝），本轮只记录待回归。无需真实账户授权。正向分支待前序补受审制品与隔离证据、共有所有者接入正式 profile/driver 后，再补对应正向连接夹具。真实账户验证另需授权私有环境。
- 因正向实施输入仍缺失保留本卡及“已阻塞”，独立负向分支状态为“待回归”。本次只更新本卡和脱敏静态记录，不修改共有代码或其他任务内容。

## 扩到前序任务 25 的本次交付

已获授权自行推进前序：已实现固定源码准备事务、Unix 模型转发补丁、原生启动 exec 锁、保持审查门控的安装/发现，以及共享受限 supervisor 的只读 Worker/宿主控制桥；已编写相关单测。ARM64 Linux VM 已完成 `--prepare-only`，退出 0，具体路径和摘要见静态记录。未运行 Cargo、测试或实机验收，未生成引擎摘要，未提升生产能力。

原“无实现可推进”依据已失效。独立只读 Worker API 已可供下一阶段编译和回归；正式 AcpClient/选模尚未消费该 API。正向正式聊天仍缺该接线、两个 GNU 架构受审引擎及隔离回执；恢复、批准写入与 MCP 仍未实施，不可只填摘要开放门控。保留卡片跟踪这些具体分支，负向用例仍可独立统一回归。前序编号卡已恢复用于记录扩展实施与余项，不修改公共计划。

## 条件式正常入口接续

此前“正式 AcpClient 未消费 Worker”的阻塞已通过实际接线消除。调用链、三项未放宽的审查门槛及清理顺序详见静态记录最新一节。当前受审引擎缺省时拒绝不变；本次未运行 Cargo、测试、实机验收或重复制品准备。任务按用户允许的只读/绑定 Chat 最小切片转为待回归，保留本卡用于统一回归。恢复、写入及 MCP 不属于已开放能力。
