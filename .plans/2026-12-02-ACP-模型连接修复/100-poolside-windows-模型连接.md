# 任务 100 · Poolside · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：x64 和 ARM64 的 Poolside 生产合约均为 `pending`。供应商正向链路仍需前序任务 16 提供固定 tar.gz 的受审安装或导入、Poolside 私有启动目录、Windows Docker 和宿主隔离。ChatGPT 分支另待任务 6 的 Windows 原生账户授权回执。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 16](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `poolside` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/poolside.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/poolside.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/poolside.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。按正式入口检查已发布的模型来源和实际固定部署。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_poolside` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_poolside -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_poolside -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 实施记录

- 已补双架构独立夹具，分别覆盖已选供应商 API key 的选模拒绝和 ChatGPT 的连接拒绝。已补 Windows 驱动独立单测，静态核对生产选模、协议与启动门槛。
- 任务 136 的 `20f8c0ed88` 已使现有双架构拒绝夹具接入共用解析器，无需暂存候选 EXE。新补单测覆盖生产安装发现与两种模型来源的启动门槛，以及 Chat 原生路由通过、Responses 路由拒绝。待两架构运行本卡绿灯命令及 Windows 驱动定向用例。本轮未执行红灯、绿灯、Cargo、单元测试或原生验收，实际命中 0 项。
- 正向供应商分支需待前序受审安装与隔离可用后独立验证。ChatGPT 原生登录证据仅影响该分支。制品、协议依据、分支预期和补验命令见 [静态记录](../../docs/dev/acp/model-connection-acceptance/windows/poolside.md)。

## 2026-12-03 快速接续

- 已核对任务 16 当前工作区、固定双架构合约、`ArchiveFormat`、正式来源选择、profile 和驱动。前序新增候选探针边界与清理未提供生产安装/导入和隔离启动；合约仍为 `pending`，真实 Poolside 私有目录入口仍拒绝。原始 PE 合约与替换 Docker 端点均无等价能力，原版诊断仅可独立提供版本和握手证据。
- 已补本卡独占 Windows 单测，覆盖两来源的正式选模能力校验、真实 Poolside profile 门槛，以及内层拒绝时命令/参数/环境/目录不变和 profile 释放后的目录清理。现有过滤条件仍预期命中 3 项。双架构网关夹具和登记无需改动。
- 可独立推进：供应商选模拒绝、ChatGPT 连接拒绝、两来源与启动拒绝均已写齐，待统一回归，无需暂存候选 EXE。任务 6 已为 `待回归`，但生产 Windows 方法保持关闭，当前连接拒绝预期仍适用。
- 正向实施仍为 `已阻塞`：需任务 16 / 共享任务 53 的受审 tar.gz 安装或经 EULA 同意的固定导入、Poolside 私有目录和 Windows Docker/宿主隔离产物。ChatGPT 正向分支另需任务 6 的原生授权回执与方法开放，并复核 Chat → Responses 的协议限制。缺口按分支记入静态记录，不将缺 ChatGPT 回执阻断供应商拒绝回归。
- 本轮未运行 Cargo、任何单元测试、红绿灯或实机验收，实际命中 0 项。补验使用本卡和静态记录中的原生双架构槽位命令，交任务 136 统一回归；因尚缺实施产物保留本卡，不删除公共计划及其他任务文件。
