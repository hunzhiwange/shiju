# 任务 104 · Cortex Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：双架构仍缺受审 TAR.GZ 配套树安装、Cortex 会话隔离及模型与 MCP 中继。无制品的选模和连接拒绝夹具已由共享提交接通，这两个独立分支待统一回归。

快速执行已补双架构拒绝夹具、独立 Windows 单测及[脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/cortex-code.md)。实际执行测试数为 0，红绿灯和原生验收留待统一回归。ChatGPT 本机授权只影响 ChatGPT 分支。

## 2026-12-03 接续核对

按 `do-task-plans-speed` 重读前序任务 20、正式 Windows 安装/发现、驱动及现有测试。共享提交 `20f8c0ed88` 已消除 `missing reviewed runtime metadata` 的前置阻塞：当前解析器接受无制品的连接和选模拒绝，仍要求正向与会话阶段提供受审运行时。API key 的 Chat → Chat 选模拒绝、ChatGPT 的连接阶段拒绝可独立在双架构统一回归；无需 ChatGPT 真实授权或制品暂存根执行这些合成拒绝用例。

正向实施依赖仍存在：合约双架构 `pending`；安装器/安装脚本缺固定 TAR.GZ 与带 `+` 版本的配套树入口；Cortex 驱动在写配置前拒绝 Windows，尚无工作区、模型和 MCP 受控中继。前序任务 20/共享任务 53 需交付受审安装、发现、入口身份与隔离，再由任务 136 收口共有模型接线，本卡消费交付补正向夹具。裸 PE、Darwin Seatbelt 启动器及缺 HTTP/工具代理的离线 LPAC 均不构成等价路径。原生双架构主机与获授权 Snowflake/ChatGPT 环境属于后续验收输入，不能替代上述实施缺口。

现有双架构夹具及三个 Windows 单测已覆盖可实施拒绝分支，不重复新增测试或修改共有文件。仅更新本卡与持久证据；未运行 Cargo、测试或实机验收，实际测试数为 0。保留本卡为 `已阻塞`，其中已实施拒绝分支为 `待回归`，补验命令沿用下文及持久记录。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 20](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `cortex-code` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/cortex-code.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/cortex-code.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/cortex.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。先核实固定 CLI 的 ACP 模型注入契约及私有 Provider 证据。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_cortex_code` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_cortex_code -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_cortex_code -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
