# 任务 129 · Kiro · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：正向原生连接仍缺任务 45/53 的受审 x64 MSI/CAB 托管安装及 Windows V3 引擎/补丁身份，ARM64 仍缺同版原生制品。现有两项驱动单测和双架构拒绝夹具已写齐；共享提交 `20f8c0ed88` 已消除无制品解析器阻塞，拒绝分支可独立待统一回归。任务 6 生产登录门槛仍关闭。本轮未运行 Cargo、测试或实机验收。[静态记录与补验入口](../../docs/dev/acp/model-connection-acceptance/windows/kiro.md)

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 45](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `kiro` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/kiro.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/kiro.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/kiro.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Responses。用实际原生 Responses 请求核对工具回放、SSE 及模型锁。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_kiro` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kiro -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_kiro -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续结果

- 保留 `已阻塞`，仅正向原生连接实施仍缺输入；API key 选模拒绝与 ChatGPT 连接拒绝已具备实施，独立列为待统一回归。
- 共享 `parse_card` 已通过 `validate_prelaunch_rejections` 接受无 runtime 的 connection / selection 拒绝，子进程沿正式网关执行，仍断言零上游请求；可启动场景继续核验受审制品。旧解析器阻塞已消除，无需任务 136 重复接线。
- 已核对任务 45 最新交付、合约、安装器及正式模型驱动。ZIP/PE/tar.gz 不能替代 MSI/CAB；Kiro 私有目录仍拒绝非 Unix，通用 Windows profile 仍仅放行 GLM。前序技能环境修复不等于模型连接接通。
- 所缺实施输入：x64 由任务 53 提供受审 MSI 数据提取与托管发布，并取得 Windows V3 Node/引擎、脚本及补丁身份；ARM64 提供同版原生制品和摘要/许可依据或受审构建。不得用 Darwin 身份或仅放开平台条件替代。
- 既有独立驱动测试、双架构拒绝夹具与正式登记已覆盖可推进分支，本轮未重复编写。任务 6 生产入口保持关闭，故 ChatGPT connection 拒绝期望仍适用；后续开放时重审期望。
- 未运行 Cargo、单元/集成测试或实机验收，有效执行数 0。统一回归入口及每架构预期两项驱动单测、一项集成测试见持久记录；当前不声称通过。
