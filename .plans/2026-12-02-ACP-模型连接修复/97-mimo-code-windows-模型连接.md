# 任务 97 · MiMo Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 13](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `mimo-code` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/mimo-code.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/mimo-code.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对受管 Chat 及工具结果回放，沿用已有选集策略。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_mimo_code` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_mimo_code -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_mimo_code -- --ignored --exact`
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

`057b84309` 已补齐任务 8 现有入口消费的双架构夹具，分别覆盖合成 API key 的原生 Chat 选模门禁和 ChatGPT 本机授权门禁，两条分支均断言上游零推理请求。静态核对了注册表、固定制品、驱动协议和拒绝阶段。未执行 Cargo、单元测试、红绿灯或实机验收。

实施受阻于前序 Windows 任务 13。当前正式制品仅提供安装发现和启动诊断。受管正向链路缺两架构的固定 stdio-only 补丁 PE、AppContainer 私有转发及受控配置读取；独立本机来源另待补齐无桌面上下文及续接的显式授权。任务 6 的原生登录证据仅影响 ChatGPT。公共验收入口暂存的私有 DACL 缺口现已消除，保留正式发现的安全校验；详见本次接续记录。

补齐后按上方定向命令复跑两架构。实际回执和补验顺序见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/mimo-code.md)。

## 2026-12-03 接续记录

- 已核对前序 `8cd7199e8b`：Windows 候选构建脚本、固定输入和 7 个单元测试已交付，但候选 PE 未构建，生产合约仍关闭两种来源。公共 `copy_runtime` 已调用私有目录助手，并有 DACL 复查断言，移除旧暂存实施阻塞。
- 在本 key 独立 `onboarding_mimo_code.rs` 补 2 个 Windows 测试：当前授权的无/有/撤销对照，以及无桌面上下文两种来源启动时的准确拒绝、无活动提示、命令覆盖未执行。代码已接到既有测试目标，本轮未运行。
- 旧驱动 `windows_mimo_code_` 名称所属模块实际仅 Unix 编译，Windows profile 创建又限定 GLM，不能据旧过滤条件声称命中；共有接线留任务 136。补验用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_mimo_code windows_mimo_code_ -- --nocapture`，两架构预期各 3 项。
- 拒绝覆盖分支待回归；整体仍已阻塞：任务 53 未交付请求绑定的私有配置、限定读取、可撤销模型/MCP IPC 及无桌面上下文/续接的可信原生授权，任务 13 未交付受审双架构候选 PE 与生产绑定；无安全等价生产路径。任务 6 仅影响 ChatGPT，原生 Chat 可在前述条件交付后独立推进。
- 未运行 Cargo、测试、构建或实机验收，运行验证数为零。保留本卡和实际缺口；公共计划与提示词未改。持久证据见 `docs/dev/acp/model-connection-acceptance/windows/mimo-code.md`。
