# 任务 122 · Cursor · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：双架构 Windows 模型桥、私有历史隔离和原生登录回执仍缺。共享脚本绑定与无制品拒绝解析已接通；前序任务正在接入双架构原版安装合约，两个模型来源继续关闭，不再将安装字段缺失列为阻塞。

已补双架构拒绝夹具、驱动单测与[静态记录](../../docs/dev/acp/model-connection-acceptance/windows/cursor.md)。原生供应商连接分支独立于任务 6 的 ChatGPT 本机授权。本轮未触发 Cargo、单测、红绿灯或原生验收。补验命令见静态记录。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 38](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `cursor` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/cursor.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/cursor.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。核对审查入口及私有配置，分别验原生账号和受管模型。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_cursor` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_cursor -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_cursor -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 2026-12-03 接续核对

- `16d86e170a` 已实现受审 Node 与绝对脚本参数绑定、合法 npm scope 路径和加载器环境过滤；提交前共享工作区已在途接入双架构 `reviewed` 原版安装合约，绑定 `node.exe`、绝对 `index.js` 与 `acp`，但 `cli_local` 和 `session_model` 均为 false。前序任务 38 的历史记录未包含该交付，以当前源码为准，安装与发现回执待回归。
- `20f8c0ed88` 已支持缺制品时的 connection/selection 拒绝；现有夹具无需运行时元数据和 `SHIJU_ACP_BOUND_RUNTIME_ROOT`，两架构拒绝对照可独立回归。两项驱动单测已覆盖 Chat 协议和双来源门控，无新增代码或重复用例。
- 真实供应商 Chat 与 `cli_local` 仍需前序任务 38 的 Windows 登录和隔离回执。受管模式还需两种 Windows `index.js` 的模型桥补丁与产出摘要，以及最终 Node/脚本参数和配置、持久历史的 DACL、所有者、重解析点及进程身份回执。现行共享驱动只接受 `acp` 参数并在非 Unix 拒绝历史；模型桥使用 Unix mode/UID/getuid，无法等价替代。共有驱动修改归 Cursor 共享卡或任务 136。
- 任务 6 私有授权存储已实施、待回归，生产本机登录仍关闭，仅影响 ChatGPT 分支；原生供应商拒绝对照不依赖该授权。
- 保留 `已阻塞`：尚缺实施所需受审 Windows 模型桥制品与隔离输入；双架构拒绝对照单独 `待回归`。本轮仅修正文档，未执行 Cargo、单元测试或实机验收，有效测试数为 0；命令沿用静态记录。
