# 任务 112 · Autohand Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 28](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `autohand` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/autohand.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/autohand.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/autohand.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对私有 Chat 环境、回收及旧会话令牌失效。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_autohand` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_autohand -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_autohand -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 实施与回归交接

- 已补双架构受审入口夹具，API key 在选模阶段拒绝，ChatGPT 在连接阶段拒绝，两者独立断言上游零推理请求。已写 Windows 协议用例及[脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/autohand.md)。
- 正向实现缺少 Windows 受审的受管 Autohand 制品与对应私有启动隔离。任务 28 的 Bun PE 合约仅提供 `cli_local`，已有 npm JS 补丁不能用于该 PE，Windows 私有启动目录目前只允许 GLM。Windows 深度接入任务 53 接通后再回补绑定分支。ChatGPT 仍另依赖任务 6 的本机授权与原生协议准入。
- 共享提交 `20f8c0ed88` 已在共用验收入口复制制品前通过私有目录助手创建 `config/acp-runtime/windows`，并补写 DACL 与文件回读断言；原暂存阻塞已消除，原生执行待统一回归。回归命令与无凭据安装树要求见静态记录。
- 按快速执行要求，本轮未执行 Cargo、单元测试、红绿灯或原生探针。有效执行数为 0，双架构回环和真实账户待验。

## 2026-12-03 续接记录

- 状态仍为 `已阻塞`，不是仅待验证：已排除共用暂存 DACL 旧缺口；当前正式双架构合约仍为 `session_model: false`，私有启动仍只允许 GLM，前序任务 28 的同日交接仍缺任务 53 的受审 Windows 受管制品及相应接线。
- 已核对等价路径：原版 Bun PE 不包含 `apply.py` 要求的 npm JS 入口与 chunk；扩大私有目录准入不能代替制品边界补丁。所需输入为受审 Windows Node/依赖入口或双架构补丁 ZIP，以及私有模型与审批接线。本卡不修改共享门禁或原版制品能力。
- 可独立推进的 API key 连接保存、选模拒绝、零推理请求及 `cli_local` Code Mode/工具 ID 续轮均已有夹具、探针或单元测试，待统一回归。Windows Chat 协议断言在 `drivers/autohand_tests.rs`，原版受管启动拒绝在 `onboarding_autohand.rs`；未新增重复用例。
- ChatGPT 单独依赖任务 6 的本机授权和绑定协议准入。通用中继转换表已有 Chat → Responses，但绑定入口对 Autohand 仍传空转换表，不能视为可兑现的正向路径。
- 本轮仅更新本卡与持久证据，保留实施未齐的卡片。未运行 Cargo、单元测试、红绿灯或原生验收，有效执行数 0；原生 x64、ARM64 的回环与真实账户验证留待统一执行。
