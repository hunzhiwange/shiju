# 任务 96 · omp · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

阻塞原因：固定 PE 安装、发现已交付，共享夹具 DACL 创建已在当前工作区补齐；Windows 前序任务 12/共享任务 53 仍缺 OMP 受限工作区、私有状态、专属模型与受审批 MCP 回环的受控启动及 ACP 宿主接线，原生供应商正向分支无法实施。拒绝分支可独立推进且已补测试，ChatGPT 正向另缺任务 6 生产授权回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 12](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `omp` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/omp.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/omp.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/omp.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对私有 Provider 注册、模型别名、重开和所选连接。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_omp` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_omp -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_omp -- --ignored --exact`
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

- 提交 `1e36efab5` 新增双架构夹具和脱敏静态记录，复用任务 8 已注册的 `acp_bound_windows_omp`。API Key 断言连接保存并选中后的选模拒绝，ChatGPT 独立断言连接建立拒绝，两条均要求上游零推理请求。
- 按固定 PE 合约核对了夹具的版本、摘要、路径与正式注册入口。共用夹具复制前需要按生产规则创建私有 `config/acp-runtime/windows`，已在[回归记录](../../docs/dev/acp/model-connection-acceptance/windows/omp.md#统一回归)交接任务 136。
- 本轮未执行 Cargo、测试或原生验收。退出码暂无，有效运行数为 0。保留两种模型来源的现有门槛，等任务 12 补齐隔离后补原生供应商正向用例，ChatGPT 另等任务 6。

## 2026-12-03 快速接续

- 重读前序任务 12 和持久回执，复核固定 PE 合约、正式 `capabilities`/`configure`/ACP 宿主路径及任务 8 的 `acp_bound_windows_omp` 登记。已排除安装/发现与当前共享夹具 DACL 创建的旧阻塞；不接管其他任务的共享修改。
- 修复 `omp_tests.rs` 的 Windows 测试 profile 首先被通用 ACL 门槛拒绝、无法触达驱动的缺陷；测试专用借用现有 GLM 私有目录，不扩大生产能力。强化拒绝后无配置、持久状态或模型 ID 残留及丢弃清理断言；新增双来源门槛和 Chat/Responses 上游协议对照用例。
- 正向 API Key 路径仍需任务 12/53 交付 Windows 工作区、私有状态和精确模型/MCP 端点的受审执行接口及 ACP 宿主接线。普通 Job、离线 LPAC、Darwin Seatbelt 均不能等价替代。ChatGPT 正向另需任务 6 的生产授权回执。详见持久回执本日续查节。
- 按 do-task-plans-speed 未运行 Cargo、测试或原生验收；有效运行数 0。驱动过滤 `windows_omp_` 预计 3 项，两架构各补验；绑定入口仍为每架构 1 项、2 个拒绝场景。统一回归命令见持久回执。实施依赖未解除，依公共计划保留本卡及已阻塞状态。
