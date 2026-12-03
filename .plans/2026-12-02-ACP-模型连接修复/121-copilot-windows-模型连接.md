# 任务 121 · GitHub Copilot · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：绑定模型仍需任务 136 交付受审 Windows 私有 profile、绑定身份隔离历史和正式启动接线；共享暂存 DACL 已实现，排除旧阻塞。ChatGPT 本机授权已写，生产门槛待任务 6 原生取证。

已补双架构连接夹具、协议及平台门槛用例、原生 BYOK 两轮探针。Cargo、单测、红绿灯和实机未执行，回归入口及待验分支见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/copilot.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 37](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `copilot` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/copilot.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/copilot.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/copilot.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat 或 Messages。分开核对本地登录与 BYOK，保留 Responses 显式限制及实际回执。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_copilot` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_copilot -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_copilot -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续记录

- 已复核正式双架构 ZIP 合约、网关能力入口、共有驱动、私有 profile、任务 6 和现有用例。没有缺安装 ZIP；仍缺共有受管启动与历史实施，不能仅标记为全部待回归。
- `copy_runtime` 已使用 Windows 私有目录入口，并有 `DirectoryGuard::open_private` 断言，暂存 DACL 不再是实施阻塞，其执行验证留待统一回归。
- 任务 136 需交付：Copilot Windows 私有临时 profile；按租户、用户、会话、规范项目和绑定身份隔离的持久历史与恢复/并发保护；精确启动参数与单次禁用更新开关；随后再评审开放两架构 `session_model`。旧 Unix 历史软链接及原版 `cli_local` 均不能等价实现所选连接绑定。
- 可独立推进的 `cli_local` Chat 两轮/工具回放、安装篡改恢复、协议和选模拒绝用例已写齐；Rust 集成 3 项、每架构绑定夹具 4 个场景及 Python 探针用例沿用现有覆盖，不重复新增。
- ChatGPT 独立缺任务 6 的两原生架构、异 OS 用户及获授权浏览器回执；该缺口不阻断 API key 原生对照，Responses 仍受 Copilot 协议限制。
- 仅更新本卡和静态记录；不修改公共计划、提示词或其他任务工作。本轮未运行 Cargo、单元测试、红绿灯或实机验收，实际执行测试数为 0。统一回归入口沿用静态记录。
