# 任务 61 · Corust Agent · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：ARM64 缺固定原版制品，两种架构的正向受管会话还缺受审 Linux 中继、进程和 MCP 隔离产物。ARM64 无制品负向选模接线已补齐。

2026-12-03 接续核对：已核对前序 `6c23cfcac3`、`0e2e59160c` 和 `7105c21b97` 的当前交付。x86_64 固定安装、`cli_local` 原生探针及双架构的 API key/ChatGPT 选模拒绝均已实施，分别待统一回归；ARM64 无制品不阻断任一选模拒绝分支或 x86_64 原生配置分支。新增 Linux 原生 Chat wire 单测，并加强拒绝后命令/参数/环境不变、目录无残留及释放后清理断言。本轮未运行 Cargo、测试或实机验收，实际命中 0 项。

剩余实施阻塞：两种架构的正向 `session_model` 与会话 MCP 需任务 15 提供按摘要核验的 Linux 中继入口及原生/MCP 进程隔离产物，再交共享驱动所有者接入；现有启动器只使用 macOS `sandbox-exec`，当前 Linux 驱动仍明确拒绝，无等价正式路径。ARM64 原生会话另需固定 GNU ARM64 制品和摘要。真实账户取证需要既有授权环境，仅阻断对应账户验收。保留本卡跟踪未完成实施；完整分支和补验命令见下方证据，不将已完成负向接线误记为实施阻塞。

提交收尾：上轮限定文件 `git diff --check` 通过，但共享 `.git/index.lock` 导致限定路径提交及随后 12 次间隔重试退出 128，未删除他人锁。本次接续确认尚无本轮协议与清理断言的提交，仅补交本卡、`corust_linux_tests.rs` 和本任务证据文档，保留实施阻塞与其他任务变更。验证仍留待统一回归，未运行 Cargo、测试或实机验收。

已实施：双架构夹具覆盖 API key（Chat）和 ChatGPT（Responses）在选模时返回 `UnsupportedCli` 且上游零推理请求。ARM64 复用 `20f8c0ed88` 的无制品解析路径。新增 Linux 驱动隔离门槛单测，任务 15 原生探针已同步选模拒绝断言。原生 `cli_local` 回环、只读图谱与真实账户全部待验。未运行 Cargo、单元测试或原生命令，红灯及绿灯实际命中 0 项。[静态记录与补验入口](../../docs/dev/acp/model-connection-acceptance/linux/corust-agent.md)

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 15](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `corust-agent` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/corust-agent.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/corust-agent.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。检查只读图谱工具按现有范围执行，并用原 call ID 完成模型续轮。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_corust_agent` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_corust_agent -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_corust_agent -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
