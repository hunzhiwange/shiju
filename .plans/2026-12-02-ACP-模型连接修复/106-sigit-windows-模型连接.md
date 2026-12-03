# 任务 106 · siGit Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

阻塞原因：Windows 前序任务 22 已有候选构建器，但 x64、ARM64 合约仍缺受审 PE/依赖回执；任务 53 的 siGit 私有启动、MCP/只读索引和技能宿主读取未接通，无法接通正向选模与正式聊天。无制品拒绝夹具的共有解析阻塞已解除。任务 6 的本机登录证据仅影响 ChatGPT 分支。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 22](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `sigit` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/sigit.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/sigit.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对固定 runtime 与私有配置，保留已有硬拒绝。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_sigit` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_sigit -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_sigit -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 实施交接

提交 `f5022454d1` 已补双架构独立夹具、驱动单测和[脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/sigit.md)。夹具分别断言 API key 的原生 Chat 选模拒绝和 ChatGPT 的连接拒绝，均预期零上游推理请求。现有门控保持关闭。

已核对正式合约、驱动与测试入口，完成 JSON 解析、Rust 源码解析和暂存差异检查。红灯、绿灯、Cargo、单元测试和实机验收均未执行。前序制品和共有接线就绪后按静态记录中的双架构命令补验。

## 2026-12-03 接续核对

- `20f8c0ed88` 已使 `parse_card` 接受无制品的连接/选模拒绝，且禁止聊天和正向场景绕过制品要求。当前双架构夹具各有 API key 选模拒绝与 ChatGPT 连接拒绝，正式执行入口分别断言零上游请求；这两个场景无需候选 PE 或真实登录，可独立进入统一回归。
- 任务 22 的 `1755173764`、`df03f7a079` 已补候选构建器和 Git 环境隔离，消除了“无候选生成路径”的旧缺口，但尚未生成或批准双架构 PE。两份正式合约仍为 `pending`，Windows 私有启动目录仍只接受 GLM。本任务不能以原版 EXE、候选构建脚本或 Linux 补丁替代缺失的生产接线。
- 保留 `已阻塞`：所缺实施输入为两个原生标准用户环境的候选 PE、依赖与审查回执，以及任务 53 的 siGit 私有启动、逐调用授权 MCP/只读索引和技能宿主读取接线。ChatGPT 分支另需任务 6 的授权回执；API key 原生 Chat 分支独立于该授权。
- 现有 2 项 `windows_sigit_` 驱动单测与双架构集成夹具已覆盖当前门槛，不重复新增用例或修改共享实现。验证留待统一回归，沿用上方槽位命令；本轮未运行 Cargo、测试、候选构建或实机验收。持久证据已同步更新。
