# 任务 53 · aionrs · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

2026-12-03：只读 Chat 候选安装、发现、绑定及 exec 边界实现和四补丁源码制备保留。发现与生产安装现已加入独立的分架构引擎摘要锚，摘要由程序内嵌的 `linux.json.reviewed_engine_sha256` 提供，不能从候选构建收据取得；替换引擎并同步伪造收据仍拒绝。本轮新增双架构攻击回归单测，未执行。

目前没有受审原生引擎可固定，摘要表为空。`supports_target` 因此关闭全部生产目标，候选引擎无法仅凭可修改收据进入 Reviewed。该门槛与写回、技能、MCP、索引分开，不撤销源码制备和正向 Rust 实现。待统一阶段在各 GNU 原生架构构建、审查安全/协议回执，再把精确补丁组合对应的 ELF 摘要经代码审查固定；不能将任意本地构建摘要直接作为生产信任锚。本轮没有 Cargo、单测运行或原生验收。

`linux-model-integration.patch` 经核对是宿主能力补丁，不在上游四补丁链中。其 aionrs 专属条件已实际合入 `drivers/mod.rs`，Linux 不再发布 `cli_local`；未消费的补丁文件已删除。保留另一组在途 aionrs 写回实现，不将其纳入本次四补丁生产合同。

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
