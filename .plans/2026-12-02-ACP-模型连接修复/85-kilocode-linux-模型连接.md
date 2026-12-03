# 任务 85 · Kilocode · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

本轮用户扩围授权覆盖该 key 所需 Linux 共有驱动与直接前置，按此授权接线；不修改 Windows。

2026-12-03 扩围实施：已自行下载并校验固定双架构 npm 制品，组装 Linux v4 ELF；补齐受审发现、Linux driver 注册、私有会话配置、始终使用的 Bubblewrap 监督器、进程内 ACP handler、Unix 模型转发、启动期 TSYNC exec 锁与请求/进程租约。原先“缺 Linux 绑定入口”不再作为实施阻塞。Chat 两轮文本、取消/撤权正向夹具及 ChatGPT 协议拒绝均已写入双架构场景，补写配置/权限/传输单测。Skill/MCP 与宿主工具继续关闭，工具 ID/结果回放属于后续受审切片，尚未实施和验收。

制备根为 `/tmp/shiju-kilocode-linux-bound/final-x64` 与 `final-arm64`，来源/摘要见同目录 `provenance.json` 和 [实施记录](../../docs/dev/acp/model-connection-acceptance/linux/kilocode.md)。正式安装器分别组装退出 0；原目录重复组装曾按规则拒绝，改用独立目录后成功。仅做摘要、语法和局部格式检查；Cargo、单元测试和原生验收均未执行，实际测试数 0。Bun FFI 与同步 seccomp 的原生行为、会话恢复和端到端正向回执待统一回归，无旁路回退。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 29](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `kilocode` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/kilocode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/kilocode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/kilocode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对 Chat Provider 导入和会话模型锁。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_kilocode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kilocode -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_kilocode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
