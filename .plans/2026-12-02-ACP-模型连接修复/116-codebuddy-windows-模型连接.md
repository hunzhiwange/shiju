# 任务 116 · CodeBuddy · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

阻塞原因：任务 32 尚未交付双架构受审 Node/npm 制品的生产安装与隔离启动，ARM64 还缺搜索与受限执行方案。无制品的连接与选模拒绝夹具已由共享解析器接通，独立待统一回归。任务 6 的登录只影响 ChatGPT 分支。

已写双架构夹具、Windows Chat 协议及模型来源/启动门控单测。按快速执行要求未运行 Cargo、单测、红绿灯或原生验收。静态依据、已观察的源码断点和补验命令见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/codebuddy.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 32](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `codebuddy` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/codebuddy.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/codebuddy.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对辅助请求、模型选项及连接撤销后的下一轮。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_codebuddy` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codebuddy -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codebuddy -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速接续核对

- 旧 `missing reviewed runtime metadata` 阻塞已消除：`parse_card` 与 `validate_prelaunch_rejections` 已接受本卡两个启动前拒绝分支，执行器可在无运行时目录时调用正式网关。本卡双架构夹具和两项驱动用例已写齐，不新增重复测试，供应商 Chat 拒绝不依赖任务 6。
- 已消费前序任务 32 的 UTF-8/LF 补丁器及单元测试交付。共享 `windows.rs` 工作区新增的 Node 脚本 ZIP 路径仅支持 `.js`/`.mjs`/`.cjs`，尚不能直接消费无扩展的 `bin/codebuddy`。不再以“完全没有 Node 支持”作为阻塞依据；该共享变更仍未提交，本卡不修改或提交它。
- 仍缺实施输入：任务 32/53 提供可消费的双架构受审 Node/npm 制品、完整依赖和补丁后摘要、固定 launcher/argv、Windows Shell 原生补丁与私有会话启动接线。`AcpLaunchProfile::new_for_agent` 的 Windows 分支仍仅允许 GLM；ARM64 搜索与受限执行等价证据也未交付。现有 ZIP/PE、GLM 分支及诊断握手不能替代正式输入，正向分支仍为已阻塞。
- 任务 6 已写 Windows 授权适配与测试，待双架构原生回归且生产入口仍关闭，仅影响 ChatGPT 分支。当前连接阶段拒绝预期保持。
- 本轮未运行 Cargo、单元测试、红绿灯或实机验收；实际执行测试数为 0。现有拒绝分支及两项驱动单测按上方命令统一回归，正向路径待前述输入再接续；详细依据已同步静态记录。保留本卡，不改公共计划及其他任务文件。
