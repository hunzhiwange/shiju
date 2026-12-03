# 任务 103 · Corust Agent · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：x64 仍缺任务 53 的受审 Corust 工作区/私有配置投影、受控进程与 OneRouter 转发契约，ARM64 缺固定原生 PE 制品及摘要。公共无制品拒绝与 x64 私有 DACL 暂存接线已消除旧阻塞；拒绝分支仅待统一回归。

已实施：新增双架构独立夹具、Windows 协议与模型来源门禁用例。原生 API key 和 ChatGPT 分别预期在选模与建立连接阶段拒绝，上游零推理。未运行 Cargo、单元测试或实机验收。 [脱敏静态记录与补验入口](../../docs/dev/acp/model-connection-acceptance/windows/corust-agent.md)

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 19](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `corust-agent` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 2026-12-03 续做复核

- 当前共享入口 `parse_card` 已接受仅连接/选模阶段拒绝的无制品条目，ARM64 无需运行时目录；`copy_runtime` 已在复制 Windows 制品前创建私有 DACL，公共回归入口已有私有目录对照。删除旧公共接线阻塞判断，不重复修改共享文件。
- 正式 x64 合同继续关闭两种来源，ARM64 合同仍为 `pending`。私有目录分配器仅允许 GLM；Corust 驱动保留写配置前的 Windows 拒绝。前序 Windows 任务 19 最新交付仅完善原版 LPAC 离线握手读取与测试，未提供模型所需工作区/配置视图和 HTTP 转发。LPAC 标准流与 Darwin 启动器均不能等价替代该受审能力，合法连接实施继续已阻塞。
- 可独立推进分支已写齐、待统一回归：双架构 API key 选模拒绝、Windows ChatGPT 连接拒绝、零上游推理；现有 `corust_windows_tests.rs` 同时覆盖 Chat 分派、两种来源门禁及配置写入前拒绝。无新增代码或重复测试需求。x64 安装发现与原版 LPAC 初始化/回收另按前序入口回归，不计作模型连接成功。
- 所缺输入：任务 53 的固定 x64 Corust 受审工作区/配置投影、受控进程与 OneRouter 转发契约；ARM64 的固定原生 PE 制品及归档/入口摘要。原生验证另需标准用户 Windows x64/ARM64 与对应网关产物；ChatGPT 分支另消费任务 6 的本机授权回执。
- 本轮未运行 Cargo、测试、红绿灯或实机验收，实际执行数为 0。保留下方原生定向入口，验证留待统一回归；完整证据与补验命令见上方静态记录链接。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/corust-agent.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/corust-agent.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/corust.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。检查只读图谱工具按现有范围执行，并用原 call ID 完成模型续轮。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_corust_agent` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_corust_agent -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_corust_agent -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
