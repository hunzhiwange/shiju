# 任务 64 · siGit Code · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：已阻塞

原因：仅正式正向会话分支仍缺实施输入：任务 41 尚未提供两种 GNU 架构的受审制品、安装回读及网关隔离回执。无制品选模拒绝的共有接线已由 `20f8c0ed88` 补齐，不再作为阻塞。

已提交：`70e6e6bc8`，包含双架构夹具、Linux 单测和脱敏静态记录。

已编写双架构 API key Chat 和 ChatGPT Responses 选模拒绝夹具，以及客户端协议和固定参数启动门控单测。当前共有解析器已允许无 runtime 的连接或选模拒绝夹具，隔离子进程不再要求制品目录；拒绝场景通过正式网关选模并断言上游推理请求为零。既有 `missing reviewed runtime metadata` 阻塞已消除，此结论来自静态检查，尚无运行回执。红灯、绿灯、单元测试及原生验收本轮执行 0 项。命令和待采集回执见 [静态记录](../../docs/dev/acp/model-connection-acceptance/linux/sigit.md)。

## 2026-12-03 接续复核

- **待回归，可独立推进**：双 GNU 架构 API key Chat 与 ChatGPT Responses 的选模拒绝夹具、`acp_bound_linux_sigit` 正式入口及 5 项 Linux 单测均已接线。本轮未发现本编号仍缺的拒绝分支实现，无需重复修改共有解析器。统一回归直接执行下列槽位命令，无需设置 `SHIJU_ACP_BOUND_RUNTIME_ROOT` 或安装私有候选。
- **已阻塞，仅正向分支**：正式 Linux profile 已接入受审表为空的 `Derived`，Linux 分派已登记条件 siGit 驱动，缺受审输出时返回 `None`。v7 制备与受限启动已写齐，但源码清单不能替代受审 ELF/库摘要与宿主隔离证明。仍需每架构受审入口及摘要、安装回读、正式网关隔离和撤权证据，再补受审后的正向夹具。
- **已排查等价路径**：手工 `sigit --acp`、私有 v6 候选及 `cli_local` 都不能替代正式受审入口；原包仍有本地文件/终端回退风险。现有拒绝路径可独立回归，正向路径保留硬门控，不虚构 runtime 元数据。
- **提交记录**：上轮 Git 索引被其他 `git status --ignored --porcelain=v1 -z` 扫描反复占用；`lsof` 已确认活跃持锁进程，未删除他人锁。两文件暂存后，限定本任务路径的 `git commit --only` 仍报 `index.lock`（退出码 128），55 次间隔 1 秒重试未提交成功。本次接续核对尚无本轮变更的提交，仅对本卡及静态记录执行独立提交，保留正向分支阻塞证据。
- **执行范围**：只做源码、夹具和前序证据静态复核；Cargo、测试、构建及实机验收执行 0 项。按公共收尾规则保留本卡，统一回归拒绝分支；前序受审输入到齐后再推进正向分支。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 41](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `sigit` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/sigit.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/sigit.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对固定 runtime 与私有配置，保留已有硬拒绝。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_sigit` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_sigit -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_sigit -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 前序任务41扩围实施

已补齐v7只读聊天源码制备、完整产物身份桥接、条件驱动及受限生产启动，详见[41号卡](../2026-12-02-ACP-Linux深度接入/41-sigit-linux.md)。固定归档和四补丁已实际制备，源码位于`target/acp-sigit-inputs/readonly-v7-final/source`。新增模型门控测试后过滤预期5项。本轮未运行Cargo、单测或原生会话；仍缺原生ELF和逐架构受审摘要/隔离回执。拒绝分支待统一回归；Skill/MCP沿用独立门控。
