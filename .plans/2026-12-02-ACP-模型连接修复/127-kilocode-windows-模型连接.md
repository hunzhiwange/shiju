# 任务 127 · Kilocode · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：双架构夹具及独立用例已编写，任务 136 已补齐 Windows 回归暂存 DACL。受管 Chat 正向仍缺 Windows 生产接线，私有启动 profile 仅放行 GLM，Kilo Code 受限启动仍限定 Darwin arm64，两架构制品合同均关闭 `session_model`。独立 `cli_local` 对话需当前完全访问授权，ChatGPT 分支另待任务 6 的本机登录。

本轮未执行 Cargo、单元测试、红绿灯和实机。原生补验命令与脱敏预期见 [Windows 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/kilocode.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 43](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `kilocode` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/kilocode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/kilocode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/kilocode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对 Chat Provider 导入和会话模型锁。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_kilocode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kilocode -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kilocode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续核对

- 状态保留 `已阻塞`，限 Windows `session_model` 正向实施：制品已受审，但尚缺 Windows 扫描器或等效只读投影的受审输入/输出摘要、辅助进程身份，以及对应受限进程与回环隔离合同；不能将 Darwin Seatbelt 启动器直接放行到 Windows。该依赖由前序 Windows 深度接入任务 53 及共享任务 136 收口，本卡不改共有门禁。
- 已排除旧阻塞：任务 43 的双架构 7.8.18 完整制品合同与安装入口均在；任务 136 已接入回归暂存 DACL。任务 6 的 Windows 授权适配器及单测已编写，状态为待回归，不再描述为缺实现；生产门槛仍关闭，缺双架构、异用户与获授权浏览器回执。
- 当前代码依据：`profile.rs::new_for_agent` 仍只让 GLM 创建 Windows 私有 profile；`drivers/mod.rs::configure` 在 Kilo 导入前执行 `verify_session_model_config`；`request.rs` 和 `kilocode_sandbox.rs` 的受限路径仍限定 Darwin arm64；`skill_mounts/mod.rs::validate` 拒绝 Windows 选集；双架构合同仍为 `cli_local=true / session_model=false`。现有 6 项 `windows_kilocode_` 单测、7 项 Python 探针单测与双架构绑定夹具已覆盖这些边界，无需重复编写。
- 可独立推进到统一回归：双架构受审安装、原版握手、原生 Chat 连接选模拒绝与零上游请求、拒绝后保留 `cli_local`。`cli_local` 对话另需对应原生主机的当前完全访问授权及隔离配置；不依赖 ChatGPT 登录。ChatGPT 分支单独等待任务 6 回执，且仍受 Chat 客户端到 Responses 上游的协议准入约束。
- 当前宿主仅以 `uname -sm` 确认为 Darwin arm64。本轮仅静态阅读，无 Cargo、单元测试、实机、付费请求或登录操作；实际运行用例数为 0。补验命令沿用证据文档，验证留待统一执行。
