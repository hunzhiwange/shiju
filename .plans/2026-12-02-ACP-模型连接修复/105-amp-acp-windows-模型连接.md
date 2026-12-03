# 任务 105 · Amp · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：前序任务 21 的 x64 与 ARM64 合同均为 `pending`，缺受审 Node 与 Amp 双包安装制品、私有状态及隔离接线。当前共有解析器已接通无制品 Windows 启动前拒绝场景，该旧阻塞已消除。任务 6 的原生授权证据缺失仅影响 ChatGPT 分支。

已实施：补齐双架构独立夹具和 Windows Messages 协议用例。原生 API key 与 ChatGPT 分别在选模和建立连接阶段预期拒绝，上游零推理。未执行 Cargo、单元测试或实机验收。 [脱敏静态记录与补验命令](../../docs/dev/acp/model-connection-acceptance/windows/amp-acp.md)

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 21](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `amp-acp` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/amp-acp.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/amp-acp.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/amp_acp.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Messages。按受审本地 ThreadWorker 的 Messages 契约检查工具流和供应商边界。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_amp_acp` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_amp_acp -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_amp_acp -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速执行接续

- 保留 `已阻塞`：前序任务 21 仍缺双架构受审 Node、双包依赖闭包及组合安装制品，Windows 私有状态与 Worker 隔离尚未接通；这属于正向连接实施缺口，不能仅改为待验证。当前合约两架构仍为 `pending`，Windows 私有 profile 仍限定 GLM，Amp 驱动在写环境及状态前拒绝。所缺输入由 Windows 深度接入任务 21/53 提供，不扩写本卡的共有驱动。
- 已排除旧阻塞：共享 `parse_card` 对非数字员工的无 runtime `bound` 场景调用 `validate_prelaunch_rejections`，现有双架构夹具可进入连接/选模拒绝回归；不再等待任务 136 修改解析器。
- 可独立推进的分支：API key Messages → Messages 的选模拒绝及零上游断言已写齐，双架构均待统一回归，不依赖 ChatGPT 授权；ChatGPT Messages → Responses 的连接拒绝亦已写齐，正向连接还需任务 6 的原生授权与跨协议准入依据。`cli_local` 保持关闭，由既有来源门禁及前序生产探针覆盖。
- 核对正式 `source_protocol`/`configure` 分派、已登记集成入口和三个 Windows Amp 单元用例，未发现本卡可独立补写的代码缺口，未重复添加测试。更新持久证据中的过期解析器结论，保留既有定向补验命令。
- 遵照 `$do-task-plans-speed`，本轮未运行 Cargo、测试或实机验收；实际运行用例数为 0，未声称双架构回环或真实账户成功。卡片因实施缺口保留，其他任务文件与变更不纳入本卡提交。
