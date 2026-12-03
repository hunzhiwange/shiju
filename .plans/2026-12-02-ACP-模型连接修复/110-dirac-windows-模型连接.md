# 任务 110 · Dirac · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：2026-12-03 复核，双架构拒绝夹具、4 项 Windows 驱动用例及正式端到端登记已写齐。共有解析器已支持无制品的连接/选模阶段拒绝，旧解析阻塞已消除；两个拒绝分支可独立待统一回归。前序任务 26 的两架构合约仍为 `pending`，受审 Node、固定依赖树、正式入口和私有启动隔离仍未交付，原生 Chat 正向实施继续受阻。任务 6 的 Windows 授权适配与用例已写齐但生产门槛仍关闭，ChatGPT 当前连接阶段拒绝不变。本轮未运行 Cargo、单元测试或原生验收，补验命令和分支预期见[静态记录](../../docs/dev/acp/model-connection-acceptance/windows/dirac.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 26](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `dirac` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/dirac.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/dirac.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/dirac.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对正式目录、隔离 Provider 环境与取消后令牌回收。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_dirac` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_dirac -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_dirac -- --ignored --exact`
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

- 当前 `acp_bound.rs::parse_card` 调用 `validate_prelaunch_rejections`，仅允许无制品卡片断言 connection/selection 拒绝，启动和实际推理仍要求受审元数据。本卡两架构各有这两个拒绝场景，已有覆盖，无需重复编写或修改共享文件。
- 独立分支：原生供应商 Chat 选模拒绝、ChatGPT 连接拒绝及现有 4 项驱动用例均已实施，留待统一回归。有效测试数仍为 0，未声称已通过。
- 剩余实施输入：任务 26/Windows 共享任务 53 交付 x64、ARM64 的受审 Node PE、完整依赖锁与文件摘要、可被正式安装器消费的入口，以及绑定会话的隔离启动和子进程回收边界。仅有候选 JS/rg 摘要不能替代，使用 npx 或自定义 EXE 会绕过现有门禁，不能作为等价路径。
- ChatGPT 独立依赖任务 6 的原生双架构授权/隔离回执及生产入口开放；即便交付，也须保留 Chat → Responses 当前绑定合同的协议边界。
- 本卡保留 `已阻塞`，仅指正向实施所缺制品和隔离；负向分支无需等待这些制品。前序 26 编号卡已清理，依据当前正式合约、驱动和 `docs/dev/acp/windows/dirac.md` 核对，未将卡片缺失当作阻塞。
