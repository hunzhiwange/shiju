# 任务 115 · Codex CLI · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：已阻塞

原因：原有双架构运行时安装实施缺口已接通，固定制品已自行下载校验并完成离线组装；仍缺 Windows x64／ARM64 原生安装、Job/DACL 与模型链路回执，本轮不获授权执行运行验收。模型来源能力继续关闭；工作台与 ChatGPT 需各自原生边界取证。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 31](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `codex` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/codex.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/codex.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/codex.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Responses。复现旧通用拒绝。验证私有历史、tool namespace、终帧和续轮。受管 ACP 与工作台各有实际入口。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_codex` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codex -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_codex -- --ignored --exact`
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

- 已补双架构独立夹具以及 Windows Responses 分派与门控单测。API key 场景独立验证选模前置门槛，ChatGPT 场景验证当前连接方法门槛，两者均要求上游零推理请求。共享提交 `20f8c0ed88` 已接通无制品的连接、选模拒绝场景；当前解析器和隔离运行入口均支持本卡现有夹具，正向场景继续要求受审安装。此项旧阻塞已排除，拒绝分支待统一回归。
- 依据、具体制品缺口及复验入口见 [脱敏静态记录](../../docs/dev/acp/model-connection-acceptance/windows/codex.md)。本轮未执行 Cargo、单测、红绿灯、Windows 回环及真实账户，实际命中 0 项。受审制品、私有启动租约和工作台入口就绪后，补齐两种架构的正向回环、错来源、恢复、取消和撤权。

## 2026-12-03 接续结论

- 核对既有交付 `b4369ad5cb`、共享接线 `20f8c0ed88` 与当前正式入口后，未发现本卡可独立补写的代码或单测缺口；不重复现有用例。
- 可独立推进：双架构 API key 选模拒绝、ChatGPT 连接拒绝与上游零请求对照已实施，待统一回归；无须受审运行时目录。继续使用本卡绿灯命令，每架构预期命中 1 项、包含两个拒绝场景。
- 仍缺实施输入：前序 Windows 深度接入任务 31／任务 53 交付双架构受审 Node＋ACP 桥＋引擎树安装入口、安装身份与私有租约／Job 隔离接线；当前双架构合约仍为 `pending`，租约只放行 GLM，工作台受管入口只编入 macOS ARM64。候选引擎及历史 DACL 函数无法等价替代，故正向分支保留已阻塞。
- ChatGPT 正向另外依赖任务 6 的本机授权回执；Windows `cfg(test)` OAuth 夹具例外不代表正式集成入口已开放。
- 详细依据与独立分支见上述静态记录。本轮未运行 Cargo、测试或实机验收，实际测试数 0；公共计划和其他任务文件保持不变。

### 提交状态

上轮按 git-commit 技能仅尝试暂存本卡与 Codex Windows 证据文档。`git add` 连续三次因 `.git/index.lock` 已存在退出 128，等待后仍未释放；未删除其他锁，未改动其他任务暂存内容。首次暂存失败后的 `git commit --only` 因本卡尚未纳入索引退出 1，未生成提交。文档 `git diff --check` 通过。锁释放后仅提交上述两个文件；本卡保留。

提交接续：已核对本卡尚无新增提交。锁曾由 PID 9076 的 `git status --ignored --porcelain=v1 -z` 持有，等待重试期间轮换至 PID 9551；不清理其他进程的锁，继续仅提交本卡和对应证据。验证仍留待统一回归。

本次提交接续结果：直接 `git add` 退出 128；等待锁消失的 40 次重试与随后 220 次定向 `git add` 重试均未取得锁（退出 2）。`lsof .git/index.lock` 最后确认持锁 PID 10200，命令仍为 `/Library/Developer/CommandLineTools/usr/bin/git -C /Users/xiangmin/worker/code/shiju/. status --ignored --porcelain=v1 -z`，父进程 32823。未终止其他进程、删除锁或采用临时索引绕过；本卡和证据文档仍待提交。

## 2026-12-03 扩大前置范围后的实际实施

- 用户已授权接续前序 Windows 深度任务 31／53。已取得双架构官方 Node 22.22.3 ZIP、固定 Codex ACP 2.5.0 与引擎 0.165.0 npm tgz，核对 SHA-256、npm SHA-512 integrity 与 Node 官方校验表；保留许可证和全部引擎文件。
- 生产 Windows 安装器新增 `archive_components` 固定补充归档接线，逐归档大小／摘要和逐文件摘要匹配后应用精确组合补丁，再复用 DACL 私有暂存、整树与 PE 校验和原子发布。双架构安装合约现为 `reviewed`，各 53 个文件／33 个 PE 映像；两种模型来源仍关闭。
- Codex Windows 私有租约校验已装 Node／绝对 JS 身份与原始空环境，驱动支持该固定前缀，启动校验只额外允许固定 `cli --shiju-model-source`。现有 Job、Node loader 清理与权限策略继续适用。
- 已新增正向组合身份、归档提取和原生 ACP 初始化测试代码，更新安装探针至正式安装、精确发现与幂等路径；探针的剩余门槛是 `codex_windows_model_native_acceptance_pending`。修复补丁器零上下文插入偏移，并补写独立回归用例。
- 实际执行仅限可信下载、校验、双架构离线制备和轻量静态检查。未运行 Cargo、单元测试或 Windows 实机验收。制品位置、准确回归命令与静态预期项数见证据文档；此前索引争用和候选安装阻塞记录为历史，不能覆盖本节最新实施。
- 后续输入为双架构 Windows 原生主机及统一回归授权，先消费正式安装入口验证无账号初始化／Job 回收与安装隔离，再验证 Responses 正向回环及各模型来源。工作台 Windows 受管入口、ChatGPT 本机授权单独留证后才能发布对应能力。本卡保留以交接剩余原生门槛。
