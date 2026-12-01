# 任务 6 · ACP 会话恢复

先阅读并遵守 [公共执行规则](plan.md)。

批次 4，依赖任务 3。状态为未开始。来源为当前 `CliWorkbenchTarget::Acp`。

## 文件与目标

使用 `crates/vw-agent/src/gateway/api/handlers/cli_workbench.rs` 的 ACP 分支和新增 `cli_workbench/recovery_acp.rs` 及独立测试。若现有入口缺少无提示加载能力，接到 `crates/libs/llm-runtime/src/acp/request.rs` 与 `acp/recovery.rs`，复用 `acp-client` 的原生 `load` 或 `resume`。本任务通过任务 3 已提供的状态返回能力，不改桌面或公共 DTO。

## 实施步骤

1. 以原 ShiJu 逻辑 ID、ACP 原生记录 ID、后端、目录、已有模型来源/选择和当前启动身份匹配记录。后端能力、项目目录与工具权限仍由网关核验。
2. 后端支持时只加载原会话上下文，成功后可接收下一条消息。网关仍在时接回原请求和状态。网关重启后上一轮的流和审批如果失效，则显示中断。缺失会话或后端不支持无提示重开时显示真实状态，禁止静默创建新会话。
3. 用原来的请求关联和审批标识区分旧轮次，重开不提交旧提示、工具调用或审批。旧运行尚活跃且状态未知时等待确认。

## 验证

新增 `workbench_recovery_acp_` 用例，先复现原 ID 的 ACP 历史不能重开。复用受控 ACP 夹具验证加载原会话、不发 prompt、过期批准不生效、模型变化以及不支持后端时的反馈。同一 ID 的展示无需桌面专属适配。

在仓库根目录运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --lib workbench_recovery_acp_`。如改动 `llm-runtime`，另运行 `python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp::recovery::tests::`，确认匹配实际相关测试。交付加载调用及无提示、无工具重放证据。
