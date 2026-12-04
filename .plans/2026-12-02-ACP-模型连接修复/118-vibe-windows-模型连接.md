# 任务 118 · Mistral Vibe · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

阻塞原因：x64 缺受审安装与私有启动，ARM64 缺受审原生制品。共用解析器的缺制品拒绝用例接线已由 `20f8c0ed88` 补齐，不再作为阻塞。任务 6 的原生授权仅阻塞 ChatGPT 正向分支。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 34](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `vibe` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/vibe.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/vibe.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/vibe.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 按模型选择。核对模式选择后的实际原生协议和辅助模型，重点观察跨协议分支。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_vibe` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vibe -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_vibe -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。

## 快速实施交接

已写双架构夹具及 Windows 单测。通过生产协议分派覆盖 Chat、Responses、Messages 和 Gemini 对照，分别描述合成供应商连接选模与 ChatGPT 连接准入。生产门槛维持关闭。共用解析器现已接纳无制品的连接及选模拒绝用例，旧的 `missing reviewed runtime metadata` 阻塞已消除。双架构各 5 个场景已写齐，独立待统一回归，不依赖运行时树或 ChatGPT 本机授权。

本轮执行用例数为 0。Cargo、单测、红绿灯及原生验收均未执行，无实际退出码。恢复后先用原生安装与隔离制品验证供应商同协议分支。ChatGPT 单独等待获授权的本机登录。运行命令、架构断点和脱敏回执字段见 [Windows Vibe 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/vibe.md)。

## 2026-12-03 接续结果

- 静态核对正式选模、生产驱动、已登记集成入口与既有两项 Windows 单测，未发现本卡可独立修复的新缺陷，不重复编写同义用例。
- 前序任务 34 新增 wheel 补丁输入检查，但合约双架构仍为 `pending`。共享安装器当前仍缺内部空格路径及 `.pyd` 引擎支持，Windows 私有配置仍仅允许 GLM；相关共享接线归前序任务 53。
- 独立可推进：供应商 Chat、Responses、Messages、Gemini 选模拒绝及 ChatGPT 连接拒绝已写齐，按上方槽位命令在两种原生 Windows 宿主统一回归。每架构预期 1 个集成测试、5 个独立场景；本轮运行 0 项。
- 仍缺实施输入：x64 需任务 34/53 交付含 Windows 会话绑定、私有配置和完整依赖的受审安装/发现/启动制品；ARM64 需原生引擎及完整 Windows 依赖的受审制品或可审计完整构建。官方原版 x64 ZIP 不含可直接应用的源码补丁，ARM64 源码和 x64 仿真均不能替代这些输入。仅 ChatGPT 正向分支另依赖任务 6 原生授权及模型温度能力。
- 状态保留已阻塞，原因是正向会话实施仍缺受审制品与私有启动条件；已写齐的拒绝分支待回归。保留此卡，未改公共计划、共享实现或其他任务。
- 本轮仅更新本卡与持久证据，Cargo、单测、红绿灯及实机验收均未执行，无运行退出码。验证留待统一回归。

上轮提交交接：`git diff --check`（持久证据文档）通过；多次等待重试 `git add` 均退出 128，提示 `.git/index.lock` 已存在。`lsof` 确认其他 Git 进程持锁，观察到的持锁命令为应用后台 `git status --ignored --porcelain=v1 -z`；未删除锁、未操作他人进程或暂存内容。当时两份任务变更未能提交。

本轮提交收尾：核对历史仅有先前夹具提交 `ff4b8d8082`，上轮证据变更尚未提交。本次仅补交本卡与 `docs/dev/acp/model-connection-acceptance/windows/vibe.md`，保留上述阻塞与索引锁历史证据；未运行 Cargo、测试或实机验收，验证仍待统一回归。

前轮提交失败证据：首次 `git add` 成功，暂存范围仅本卡与 Vibe 持久证据，`git diff --cached --check` 通过。随后 `git commit --only` 遇索引锁退出 128；等待 15 秒重试、再每 5 秒重试 12 次，仍被锁拒绝；随后按秒观察锁释放共 90 秒，未获得提交窗口。`lsof .git/index.lock` 依次确认 PID 11683、12240、15079 的后台 Git 扫描持锁；最后核对 PID 15079、父 PID 32823，命令为 `/Library/Developer/CommandLineTools/usr/bin/git -C /Users/xiangmin/worker/code/shiju/. status --ignored --porcelain=v1 -z`。未删除锁或停止其他进程，未更改他人暂存内容。任务仍待提交；本段补充可能尚未进入索引，恢复后重新暂存本卡再执行上述仅含两文件的提交。

最终提交收尾：通过仓库外临时 `GIT_INDEX_FILE` 从当前 HEAD 初始化，仅复制主索引中本任务两路径的 stage-0 条目，完成普通提交 `a09fc878896dbdeebab900f097dc5f291587c9a7`（`docs(acp): 更新 Vibe Windows 连接阻塞与回归边界`）。提交前后主索引全部条目逐字节核对一致，两任务路径无反向暂存；其他任务索引未改。前述失败记录作为历史证据保留。本卡最新索引争用与收尾记录依指示保留未暂存，实际证据文档已提交。仍未运行 Cargo、测试或实机验收，正向制品阻塞与统一回归安排不变。
