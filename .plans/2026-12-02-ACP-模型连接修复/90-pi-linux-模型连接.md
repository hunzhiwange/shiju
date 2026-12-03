# 任务 90 · PI · Linux 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9

状态：待回归

2026-12-03 用户扩大到前序 Linux 任务 37，先实现可完整约束的无工具模型候选。本轮已组装并重复生成两个 GNU 架构运行树和完整 `managed_files`，固定 Node、内部 Pi 包、exec-lock 与 Linux loader/库；已实现 `acp_host_io::pi_linux::spawn_candidate`，以离线命名空间、Node Worker 原生 Pi RPC 和私有 AF_UNIX 宿主模型桥完成候选接线。旧的“缺完整摘要、只有 Darwin 隔离入口”已不再适用于该候选。详细输入、制品路径、摘要、命令见 [Linux 候选说明](../../patches/acp-model-source/pi/LINUX.md)。

可独立回归：现有双连接选模拒绝、3 项 `acp_linux_pi_` 单测、原生 `cli_local` 探针；新增 4 项 Rust 边界单测、1 项 ignored 原生 ACP/Pi 两轮与活动流取消清理用例、5 项 Python 组装单测、3 项 Linux JS 合同单测。两个架构分别组装并非 authoring 重组装，4 次准备命令退出码 0、每树 20109 文件，均未执行 Linux ELF 或供应商代码。Cargo、全部单测与实机验收仍未运行，实际测试数 0。

范围与后续门槛：生产 `Profile::Local`、正式选模夹具及能力拒绝保持现状；候选只消费私有中继 bearer，不公开宿主工作区、原生/外部工具、Skill/MCP 或图片。下一步在两种原生 GNU 主机统一回归候选与隔离拒绝，再由共享模型/启动任务接正式注册、选模与连接撤权；没有原生回执前不得提升生产支持。真实账户另需获授权环境。原生 read 同 ID 回放、外部工具审批和跨候选实例恢复不在本轮受限范围内，继续门控，不能以模型候选替代其验收。

历史提交 `9bdbf8a4a` 与 `93712eb1e` 补齐双架构选模拒绝、协议与无残留断言；其旧阻塞证据以本次候选记录修正。保留本卡跟踪统一回归和正式入口采纳，公共 plan.md/prompt.md 不变。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Linux 深度接入任务 37](../2026-12-02-ACP-Linux深度接入/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `pi` 在 Linux 的模型连接与会话链路。使用对应 GNU 原生制品和现有隔离。以当前 Linux 驱动的 wire 为准。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/linux/pi.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/linux/pi.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/pi.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对当前 Agent 与引擎版本、私有 Provider 及工具结果。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_linux_pi` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_pi -- --ignored --exact`
- 绿灯命令：`python3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_linux_pi -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-unknown-linux-gnu 与 aarch64-unknown-linux-gnu 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
