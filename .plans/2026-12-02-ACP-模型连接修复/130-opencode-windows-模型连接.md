# 任务 130 · OpenCode · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：Windows 生产启动还缺 OpenCode 内部 HTTP 进程认证及私有 XDG、管理员策略的受审接线。原生供应商正向用例等待这些条件，ChatGPT 另等待任务 6。任务 136 的 `20f8c0ed88` 已补齐公用夹具 DACL 暂存，拒绝分支独立待回归。已修正 Windows 探针的拒绝判定，并补齐双架构拒绝用例及 [静态回归记录](../../docs/dev/acp/model-connection-acceptance/windows/opencode.md)。Cargo、单测和原生验收均未执行。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 46](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `opencode` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/opencode.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/opencode.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 按模型选择，截图组合为原生 Responses。复现旧通用拒绝。验证 @ai-sdk/openai、主及辅助请求、两轮工具历史和私有 XDG。已有 Chat 回执只作对照。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_opencode` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_opencode -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_opencode -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 快速接续记录

- 已排除旧缺口：任务 46 的 `04f51baa74` 已实现固定 Windows 监听参数和私有状态 DACL，新增五项独立驱动用例；任务 136 的 `20f8c0ed88` 已接通回归暂存 DACL。当前 profile 已接受 GLM/Kimi，仍未接受 OpenCode，不能继续沿用“仅接入 GLM”的旧描述。
- 现有双架构三分支连接夹具、两项独立用例和前序五项驱动用例已覆盖当前拒绝边界，不新增重复测试。原生供应商 Responses/Chat 选模拒绝、ChatGPT 连接拒绝及参数/私有状态保护独立待统一回归。供应商分支不依赖任务 6。
- 正向实施保留 `已阻塞`：尚缺前序任务 53 的受审 Windows 执行边界及生产接线，具体包括内部回环服务与原生工具隔离合同、最终子进程环境的一次性 HTTP 认证、OpenCode 私有 XDG profile 与管理员配置冲突拒绝。Job Object 和 Darwin Seatbelt 均不能等价提供该 Windows 权限边界；共享入口按公共归属交由任务 53/136 收口。
- 任务 6 已编写 Windows 授权适配和单测，状态待回归；生产本机入口仍限制 Unix。ChatGPT 正向另需双架构、异用户及获授权浏览器回执和生产开放，只影响该分支。
- 恢复正向实施需上述受审边界与接线交付；统一拒绝回归可先在两种原生 Windows MSVC 主机准备各自 1.19.5 无凭据安装树执行，命令及预期命中数见静态记录。本轮仅静态检查，Cargo、测试和实机验收均未运行，实际测试数为 0。保留本卡，不修改公共计划和其他任务。

上轮提交交接：`git add` 因共享 `.git/index.lock` 存在返回 128；等待后重试 45 秒仍未释放，提交脚本返回 75。未删除锁，两个文档变更留在工作区，当时尚未提交。后续仅暂存并提交本卡和 `docs/dev/acp/model-connection-acceptance/windows/opencode.md`；其他任务的暂存及工作区内容保持原样。

本次提交收尾：已核对历史，尚无本次接续文档的既有提交；共享锁持有者为 PID 16870 的 `git status --ignored --porcelain=v1 -z`，等待其释放后重试。不删除锁、不修改其他任务暂存内容；本次仍不运行 Cargo、测试或实机验收，正向实施阻塞证据保留。
