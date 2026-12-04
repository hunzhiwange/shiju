# 任务 27 · DimCode · macOS 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

待验原因：受审制品从请求私有的 `DIMCODE_HOME/dimcode.sqlite` 读取原生会话，ARM64 受管续轮仍需原生确认。Intel 已补无制品的 API key 和 ChatGPT 网关选模拒绝、零推理请求夹具与来源校验用例，正向受管验收仍缺 Intel 受审制品及启用证据。见[脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/macos/dimcode.md)。本轮未执行 Cargo、单元测试、红绿灯或原生验收。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[现有模型来源支持记录](../../docs/shiju/acp-model-source/support-status.md)和正式驱动。

预计会话范围：只处理 `dimcode` 在 macOS 的模型连接与会话链路。分别核对 Apple 芯片和 Intel 的制品与门控。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/macos/dimcode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/macos/dimcode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。
- 生产：若回执指向该适配器，修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs` 中对应分支。本卡负责本 key 的共有驱动修复。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对审查可执行入口及运行时重建时的连接绑定。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_macos_dimcode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dimcode -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_macos_dimcode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-apple-darwin 与 aarch64-apple-darwin 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
