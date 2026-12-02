# 任务 57 · Stakpak · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：前序任务 43 仅提供正式 `cli_local` 制品合同和 overlay 补丁摘要。两个 GNU 架构尚缺带可信摘要的受审托管入口、ACP/MCP 进程隔离及正式模型绑定，无法实施 `session_model` 正向链路。

2026-12-03 按 `do-task-plans-speed` 接续：核对当前基线 `7478a8535b`、正式驱动与前序交付后，上述受管实施阻塞仍存在。原版双架构安装合同和摘要已齐；独立的选模拒绝、启动拒绝与 `cli_local` 探针均已实施，分别待统一回归，不受缺少受管候选影响。本轮新增固定原版 CLI 入口不能写入受管中继配置的单测，与 overlay 拒绝共用断言；不修改共享 driver 或放行能力。具体分支及所缺输入见静态记录的接续核对表。

本轮未执行 Cargo、测试或实机验收。后续每个 GNU 原生架构分别运行下列已有集成命令（预期 1 项）；`python3 scripts/cargo_slot.py cargo test -j 1 -p llm-runtime --lib acp_linux_stakpak_` 预期命中 5 项。`cli_local` 回归沿用前序 Linux 验收记录。正向绑定需前序交付两架构受审 ELF、摘要与正式安装入口、ACP 文件/网络和 MCP 进程隔离，并由共享 driver 所有者完成模型接线；真实账户回执另需已授权环境。由于正向实施仍缺前序制品与隔离合同，保留本卡为已阻塞，不仅以缺运行验证阻塞全卡。

提交 `230264899` 补齐双架构选模拒绝夹具、Chat 协议及全访问授权单测，并同步原版 Linux 探针的网关错误断言。Cargo、红绿灯、单测和实机均未执行。具体制品及补验入口见 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/stakpak.md)。前序交付后，补 API key Chat 与合同允许的 ChatGPT 请求，两架构分别留存回环及获授权账户回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 43](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `stakpak` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/stakpak.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/stakpak.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对隔离配置、Provider key 与代理子请求。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_stakpak` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_stakpak -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_stakpak -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
