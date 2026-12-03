# 任务 111 · DimCode · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：正向启动仍依赖任务 27/53 提供生产可消费的 x64 受审补丁制品、ARM64 同版本受审原生入口，以及 Windows 共有启动配置的 DimCode 私有 DACL 根。无制品拒绝分支已接通，独立待回归。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 27](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `dimcode` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/dimcode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/dimcode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/dimcode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对审查可执行入口及运行时重建时的连接绑定。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_dimcode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_dimcode -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_dimcode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 本轮实施记录

已补独立双架构夹具、Windows 协议和来源门禁用例及 [脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/dimcode.md)。核对了两架构合约、正式驱动、选模和共享夹具解析器。两架构合约均为 `pending`，共有解析器静态路径会先返回 `missing reviewed runtime metadata`。API key 的选模拒绝与 ChatGPT 的连接拒绝各自独立。后续按静态记录中的命令分别复验。

本轮未执行 Cargo、单元测试、红绿灯、原生回环或真实账户测试。

## 本轮接续核对

- 共有提交 `20f8c0ed88` 已允许无运行时的非数字员工 Bound 卡片，只接纳连接/选模阶段拒绝；原 `missing reviewed runtime metadata` 解析器阻塞已消除。现有两架构夹具符合该约束，API key 选模拒绝和 ChatGPT 连接拒绝可独立进入统一回归，不依赖原生 DimCode 入口或任务 6 的真实登录。
- 正式分派仍为 Chat；既有 `dimcode_windows_tests.rs` 已覆盖两种上游配置的客户端协议、两种来源门禁、私有 Provider 无覆盖与清理。未发现需本卡补写的独立行为或用例，不改共有所有者文件。
- 前序提交 `82db138a9c` 已新增 x64 固定 TGZ 的离线 ZIP 候选制备及 5 个单元用例，不能再视作完全无替代路径。该路径尚缺实际候选 ZIP 摘要、获授权的不可变 HTTPS 地址及重分发依据；若无法提供，任务 53 仍需支持固定 TGZ 与受审二进制补丁。ARM64 仍缺同版本受审原生入口或获许可/授权的固定源码构建。两架构合约仍为 `pending`，`new_for_agent` 的 Windows 私有 DACL 根仍仅允许 GLM。
- 因正向链路仍缺实施输入及共有安装/隔离接线，保留 `已阻塞`；拒绝分支已实施，仅待回归。补验沿用上文两架构定向命令及持久记录，不把尚未执行的拒绝结果记为成功。
- 本轮未运行 Cargo、单元测试、候选制备或实机验收，有效测试数 0；全部验证留待统一回归。
