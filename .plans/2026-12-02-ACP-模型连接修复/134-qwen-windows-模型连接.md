# 任务 134 · Qwen Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

阻塞原因（2026-12-03 复核）：x64 已有 `reviewed` 原版安装与 Node/绝对 JS 发现入口，但两个模型来源仍关闭；`session_model` 尚缺共享私有启动 profile、驱动对已核验 JS 首参数的支持及受管补丁安装。ARM64 仍缺完整依赖闭包的受审固定 ZIP。历史目录 DACL 和管理员路径已实施，共享运行器也已允许无运行时夹具验证连接/选模拒绝，不再将这两项列为未接线。

提交 `de392372f` 编写了双架构 API key 选模和 ChatGPT 连接拒绝夹具、固定 Chat 协议和两种模型来源的门槛用例，并修正深度探针的选模错误文案。Cargo、单元测试、红绿灯和两种架构的原生验收均未运行。分别补验原生 Chat 正向连接及 ChatGPT 条件，命令和脱敏记录见 [Windows Qwen 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/qwen.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 50](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `qwen` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/qwen.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/qwen.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。检查固定 Chat Provider 与主、辅助请求的实际绑定。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_qwen` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。


## 2026-12-03 快速续办复核

- 前序交付 `103ce6f7f6` 已消费共享 `16d86e170a` 的 Node/JS 身份接口：x64 官方 0.26.7 ZIP 固定 1,418 个文件，生产安装/发现可返回绝对 Node + 绝对 JS；仅安装、发现开放，`cli_local=false`、`session_model=false`。ARM64 仍为 `pending`，npm + Node + ConPTY 候选不能替代缺少原生搜索依赖的完整固定 ZIP。
- 共享 `20f8c0ed88` 已让 `parse_card` 调用 `validate_prelaunch_rejections`，接受仅含 connection/selection 拒绝的 `runtime:null` 卡。本卡双架构各两种拒绝场景无需改写，独立于 ACP 制品可进入正式网关回归；此处 `null` 表示未提供可用于模型启动的运行时，不再表示 x64 无安装制品。
- 现有 `acp_qwen_windows.rs` 两个测试已区分 x64 来源门禁与 ARM64 制品门禁；`qwen_windows_tests.rs` 四个测试已覆盖历史目录和管理员路径；前序 Python 安装/探针测试覆盖完整 Node/JS 身份、依赖闭包及篡改。未发现需要本卡重复编写的用例或平台代码修复。
- 正向 `session_model` 首个实现断点仍在任务 1/136 所有的 `AcpLaunchProfile::new_for_agent`：Windows 仅允许 GLM/Kimi；Qwen 驱动只接受纯 ACP 参数，不能消费 Node + JS 首参数。任务 50/53 仍需审定受管补丁安装、认证/模型锁与请求回读，不能把 x64 原版合约直接开启为受管模型运行时。`cli_local` 另需完整 Node/JS 权限指纹及原版配置、信任/审批/撤权审核；共享修复按原文件归属接续。
- 可独立推进：双架构 API key 选模拒绝、ChatGPT 连接拒绝，以及 x64 安装/发现和历史目录安全分支均列待统一回归。正向连接继续已阻塞，所缺输入为共享私有启动与权限身份接线、x64 受审补丁运行时、ARM64 完整固定 ZIP；接通后再补正向会话用例和两架构原生回执，缺原生机器或账户只影响对应验收，不替代实现缺口。

本轮仅静态核对并更新本卡和持久回执，未运行 Cargo、测试、供应商程序或实机验收；运行命中仍为 0。定向补验命令沿用持久回执，卡片保留以追踪实际实施阻塞，不宣称模型连接已完成。
