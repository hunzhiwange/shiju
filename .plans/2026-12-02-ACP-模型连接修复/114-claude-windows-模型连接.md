# 任务 114 · Claude Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：前序任务 30 缺少两架构受审 Node 多包安装和 Claude 私有状态、企业策略接线，绑定 Messages 和独立 `cli_local` 的正向生产路径无法实施。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 30](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `claude` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/claude.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/claude.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/claude.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Messages。复现截图中的 Messages 至 GPT 请求，先验原生 Messages 对照。保留 SDK 采样、thinking 签名、辅助模型和企业策略边界。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_claude` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_claude -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_claude -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速执行记录

双架构拒绝夹具和 Windows 单测已编写。正式安装合同仍为 `pending`，现有单文件 PE 安装路径只识别 ACP 入口，无法启动固定 npm 包中的 Claude ACP JavaScript。共享提交 `20f8c0ed88` 已补无制品的启动前拒绝解析支持，旧 `missing reviewed runtime metadata` 阻塞已消除。ChatGPT 连接另待任务 6 的授权，原生供应商分支独立跟进前序制品。具体静态依据、待补项和命令见 [Windows 模型连接记录](../../docs/dev/acp/model-connection-acceptance/windows/claude.md)。本轮未执行 Cargo、单测、红绿灯或 Windows 实机，实际用例数为 0。

### 2026-12-03 快速接续

- 已复核前序任务 30 和提交 `4d5582d277`：候选包逐文件/依赖声明审计已补齐，但完整依赖锁与正式受审 Node 多包安装/发现/启动合同仍缺，双架构保持 `pending`。独立 PE 是 SDK 引擎，GLM 入口限定自身 key，均不能替代 Claude ACP。
- **待回归分支：** 现有双架构夹具、两项 Windows 单测及正式注册已齐备；共享解析器现已接受仅 connection/selection 拒绝的无制品场景。Messages API key 拒绝独立于任务 6，可先统一回归；ChatGPT 生产授权入口仍关闭，连接拒绝预期不变。
- **保留已阻塞分支：** Messages 正向与 `cli_local` 仍需任务 30/53 的受审 Node 多包合同、完整依赖锁，再接 Claude Windows 请求/持久状态 DACL、精确入口和引擎身份及企业策略。原生 Windows 双架构和授权回执仅属于后续验证条件，不能用它们掩盖尚缺的实施输入。详见持久证据的接续核对。
- 本次不重复修改已有代码或测试，只更新过时证据；未运行 Cargo、单测或实机验收，实际测试数为 0。因仍缺实施输入保留本卡 `已阻塞`，拒绝分支明确为 `待回归`。
