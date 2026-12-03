# 任务 125 · Gemini CLI · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：任务 41 的 Windows x64、ARM64 Gemini 合约仍为 `pending`，缺可消费的受审原版/受管发布制品及 Gemini 专属私有历史、管理员配置和启动适配。共享固定 Node/JS 身份与无制品启动前拒绝接线已提供，旧共享接口与解析器阻塞已消除。任务 6 已实施待原生授权回归，Windows ChatGPT 生产入口仍关闭，仅影响 ChatGPT 分支。

已完成：原生 Gemini 路由正向、Responses 不兼容及双模型来源门槛单测；独立供应商与 ChatGPT 拒绝夹具。补验见 [Windows 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/gemini.md)。本轮未执行 Cargo、测试或实机验收，实际执行用例数为 0。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 41](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `gemini` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/gemini.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/gemini.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/gemini.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Gemini。观察 generateContent/streamGenerateContent 的真实请求；保留 thoughtSignature、媒体及并行工具边界。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_gemini` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_gemini -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_gemini -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 续办交接（2026-12-03）

- 已核对共享提交 `16d86e170a` 的固定 Node/JS ZIP 与绝对脚本参数身份，以及 `20f8c0ed88` 的无制品启动前拒绝接线；无需再等待任务 136 补解析器。
- 现有两项 `windows_gemini_` 单测和双架构两个拒绝场景已写齐，不重复新增。API key 选模拒绝与 ChatGPT 连接拒绝可独立待回归，不依赖受审制品或真实账户；使用静态记录中的槽位命令，每架构预期单测 2 项、集成 1 项。
- 实施仍阻塞：`candidate.packaging` 不是 `reviewed` 合约；Gemini driver 的命令 basename、非 Unix 历史拒绝、Windows 管理员路径及 profile 私有目录门槛尚未适配。所需输入为任务 41 的双架构受审 ZIP、完整运行树、补丁身份及生产适配，共有文件交任务 41/136。私有原版探针不能替代正式路径。
- 本轮只更新本卡与独占静态记录，保留其他任务工作；未运行 Cargo、测试、打包或实机验收，实际用例数 0。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。
