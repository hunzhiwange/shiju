# 任务 134 · Qwen Code · Windows 模型连接

先阅读并遵守 [公共执行规则](plan.md)。

批次：【批次 3】 依赖：任务 1、7、8、9，ChatGPT 分支另依赖任务 6

状态：待回归

当前边界（扩围实施后）：x64 与 ARM64 已分别具备 1,418 / 1,403 文件的受审补丁运行树、完整 Node/JS 权限身份、原生权限握手回读，以及本卡补齐的私有 profile、主辅模型锁和实际受管启动校验。已编写双架构 Chat 正向两轮、工具 ID 回放、取消、撤权和协议/连接拒绝夹具，两个目标的 `session_model` 接线均已齐。尚未执行 Cargo、测试或原生请求，按公共计划保留本卡为待回归。任务 50 的 Windows 技能挂载和完整 MCP 共存仍单独追踪，不阻断本卡无挂载模型连接回归。

提交 `de392372f` 编写了双架构 API key 选模和 ChatGPT 连接拒绝夹具、固定 Chat 协议和两种模型来源的门槛用例，并修正深度探针的选模错误文案。Cargo、单元测试、红绿灯和两种架构的原生验收均未运行。分别补验原生 Chat 正向连接及 ChatGPT 条件，命令和脱敏记录见 [Windows Qwen 静态记录](../../docs/dev/acp/model-connection-acceptance/windows/qwen.md)。

目的：修复已授权客户端连接的误拒绝，并验收本适配器真实协议。

来源任务：[Windows 深度接入任务 50](../2026-12-02-windows-acp-深度打通/prompt.md)，按该 key 的安装与隔离产物核对。

预计会话范围：只处理 `qwen` 在 Windows 的模型连接与会话链路。复用已有 DACL、重解析点与进程隔离。ChatGPT 使用任务 6 的本机授权，原生协议连接独立验收。

## 文件

- 测试夹具：`crates/vw-agent/tests/fixtures/acp-model-connections/windows/qwen.json`。
- 证据：`docs/dev/acp/model-connection-acceptance/windows/qwen.md`。
- 核对：`crates/libs/llm-runtime/src/acp/model_source/drivers/qwen.rs` 与 `crates/libs/llm-runtime/src/acp/model_source/drivers/mod.rs` 的正式分支。

## 上下文

基线客户端协议为 Chat，复核当前平台驱动的真实协议。检查固定 Chat Provider 与主、辅助请求的实际绑定。

## 测试计划

- 失败验证：为任务 8 登记的 `acp_bound_windows_qwen` 写入真实适配器和正反期望。修前验证是否在连接准入、协议转换或代理启动失败。共享修复已消除该红灯时，记录旧路径依据及当前正反对照。
- 红灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact`
- 绿灯命令：`py -3 scripts/cargo_slot.py cargo test -j 1 -p vw-agent --test model_connections_end_to_end --features model-connection-test-support acp_bound_windows_qwen -- --ignored --exact`
- 模拟策略：运行真实网关与 ACP，回环替代远端授权和推理。真实账户另行留存获授权回执。

## 步骤

1. 在 x86_64-pc-windows-msvc 与 aarch64-pc-windows-msvc 分别用 `rustc -vV` 核对主机，确认对应运行时的版本、制品和实际连接方式。安装前序缺失时写清具体制品或隔离缺口，完成其余对照。
2. 从正式聊天入口选择客户端模型。先验本协议合法连接，再验证可兑现的 ChatGPT 组合。核对两轮、工具 ID 和结果回放、取消与撤权。若支持本地模型来源，用其自有配置跑隔离对照。
3. 修复当前平台独有实现中已证实的缺陷。需改本 key 共有 driver 时由本 key 的 macOS 卡或任务 136 执行，附上最小失败证据并回补本卡验证。其余共有问题归相应编号任务。
4. 分别记录合同不适用、真实运行条件缺失、回环成功与真实账户成功。只发布已有实际原生回执的能力。

## 验证

- 两个原生架构分别留证，每次绿灯命中 1 项。报告退出码、请求协议、脱敏认证布尔值及已执行的分支。
- 合法组合有真实回复和符合合同的续轮。错误来源或撤权按现有阶段拒绝且上游零请求。因合同拒绝的组合记录可复核依据和实际拒绝结果。


## 2026-12-03 快速续办复核

- 前序交付 `103ce6f7f6` 已消费共享 `16d86e170a` 的 Node/JS 身份接口：x64 官方 0.26.7 ZIP 固定 1,418 个文件，生产安装/发现可返回绝对 Node + 绝对 JS；仅安装、发现开放，`cli_local=false`、`session_model=false`。ARM64 仍为 `pending`，npm + Node + ConPTY 候选不能替代缺少原生搜索依赖的完整固定 ZIP。
- 共享 `20f8c0ed88` 已让 `parse_card` 调用 `validate_prelaunch_rejections`，接受仅含 connection/selection 拒绝的 `runtime:null` 卡。本卡双架构各两种拒绝场景无需改写，独立于 ACP 制品可进入正式网关回归；此处 `null` 表示未提供可用于模型启动的运行时，不再表示 x64 无安装制品。
- 现有 `acp_qwen_windows.rs` 两个测试已区分 x64 来源门禁与 ARM64 制品门禁；`qwen_windows_tests.rs` 四个测试已覆盖历史目录和管理员路径；前序 Python 安装/探针测试覆盖完整 Node/JS 身份、依赖闭包及篡改。未发现需要本卡重复编写的用例或平台代码修复。
- 正向 `session_model` 首个实现断点仍在任务 1/136 所有的 `AcpLaunchProfile::new_for_agent`：Windows 仅允许 GLM/Kimi；Qwen 驱动只接受纯 ACP 参数，不能消费 Node + JS 首参数。任务 50/53 仍需审定受管补丁安装、认证/模型锁与请求回读，不能把 x64 原版合约直接开启为受管模型运行时。`cli_local` 另需完整 Node/JS 权限指纹及原版配置、信任/审批/撤权审核；共享修复按原文件归属接续。
- 可独立推进：双架构 API key 选模拒绝、ChatGPT 连接拒绝，以及 x64 安装/发现和历史目录安全分支均列待统一回归。正向连接继续已阻塞，所缺输入为共享私有启动与权限身份接线、x64 受审补丁运行时、ARM64 完整固定 ZIP；接通后再补正向会话用例和两架构原生回执，缺原生机器或账户只影响对应验收，不替代实现缺口。

本轮仅静态核对并更新本卡和持久回执，未运行 Cargo、测试、供应商程序或实机验收；运行命中仍为 0。定向补验命令沿用持久回执，卡片保留以追踪实际实施阻塞，不宣称模型连接已完成。


## 2026-12-03 受管 x64 制备与驱动实施

本轮已实际制备受管运行树，不再停留于原版安装：生产 x64 合约固定五个原版输入和补丁输出，新增内置 `qwen.patch`（SHA-256 `220d2f4856963a2e9b0bbb08e9aa6cebec552cb550e0f4d18a3d0a9bfc09590e`）。私有制备目录为 `/tmp/shiju-qwen-windows-managed-20261203-v2`，`runtime/` 内含完整 1,418 文件，`receipt.json` 保存来源、摘要及零供应商进程执行记录。原版输入缓存 `/tmp/shiju-qwen-win.2dJQQI/qwen-win-x64.zip` 已按固定 SHA-256 回读；没有下载新版本或纳入无来源文件。

制备入口 `patches/acp-model-source/qwen/prepare_windows.py` 校验 ZIP、完整原版清单、受审 recipe 和五个输出，再生成生产 unified patch 与合同。首次无上下文 diff 暴露共享补丁器对纯插入行的定位差异，现改为一行上下文，使用生产 `apply_reviewed_patch` 重新制备后 1,418 文件摘要全部一致；这是制品制造步骤，不是单元测试或实机验收。Windows 权限指纹固定整个运行树为 `40010e2b33815279b42595e4ede1f4c31713177e8afd1abfbfead88abec4ecf2`，包括 Node、脚本、权限实现及原生依赖，不只识别 Node 名称。驱动验证完整 Node/JS 安装身份，私有 QWEN_HOME 与请求凭据随 profile 回收，历史按租户/项目/会话持久化并跨模型修订保留；Windows 受管环境使用既有清空继承凭据路径。

已编写 Windows 私有配置正向用例（主辅模型、私有中继、回收）、历史轮换隔离用例、权限身份及制备单元测试；尚未运行。`cli_local` 仍关闭。第一阶段暂不打开 `session_model`，等待本波任务 115 的共有文件写入完成后立即接续以下精确接线，避免并发覆盖：

- `model_source/profile.rs::new_for_agent` 允许 Qwen 分配既有私有目录，但分配前验证空配置环境与完整 Qwen 安装身份；`bind_state_root` 为 Qwen 持有状态父目录 guard。
- `managed_runtime/windows.rs::verify_launch` 对 Qwen 受管参数先调用 `acp_access_policy::access_policy::qwen::verified_entry` 核对完整固定树与精确七项受管后缀，再用前三项基参数核对已发现安装，不放宽其它 key 或本地来源。
- `windows.rs::native_directory` 给 Qwen 受管补丁单独的摘要目录身份，避免旧原版 0.26.7 目录与补丁版冲突；同步本卡回环夹具位置。
- `acp-client/src/client/process.rs` 的 Qwen NPM pin 使用 Windows argv 首项的绝对 JS 作为 bootstrap，不得误把 node.exe 写入 bootstrap。

制备复跑（不执行供应商代码）：

```powershell
py -3 patches/acp-model-source/qwen/prepare_windows.py --archive "$env:SHIJU_QWEN_FIXED_ZIP" --output "$env:SHIJU_QWEN_PRIVATE_OUTPUT"
```

回归沿用下文定向命令，新增 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_`。完整受管树的权限身份原生静态验证需设 `SHIJU_QWEN_WINDOWS_REVIEWED_RUNTIME` 指向上述 `runtime/`，再单独运行 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-access-policy windows_qwen_permission_identity_matches_reviewed_tree -- --ignored --exact`（名称需包含实际模块路径时使用定向过滤并确认命中数）。Cargo、单元测试与原生验收继续留待统一回归。


## 共有 API 稳定后的正式接线

消费任务 115 提交 `a7638e51d0` 后，已完成此前列出的 Qwen 接线：共享 profile 允许 Qwen，拒绝调用者配置环境，并保持状态根目录 guard；驱动核验完整 Node/JS，使用请求私有配置与跨修订持久历史。Windows 安装按补丁摘要分配 `qwen-0.26.7-x86_64-model-source-220d2f485696`，避免覆盖旧原版。模型 profile 的前三项基参数可用于准备检查；实际受管 spawn 必须是完整十项参数且整树权限指纹匹配，否则在进程启动前拒绝，不能回落到 CLI 本地认证。

额外修复跨架构补丁选择：同一 key 的 x64 补丁不得注入未声明补丁的 ARM64 组件合同；`select` 只把当前目标声明的补丁交给验证与安装。已编写双架构真实合同用例。任务 50 正在补齐并提交 JS bootstrap pin、Windows 权限回读、本机来源和 ARM64 原版组件；本卡消费其产物，保留它的改动。

x64 `acp_bound_windows_qwen` 已使用受管 Node 运行时，包含 Chat 正向两轮、glob 工具与原 ID 回放、取消、撤权后零请求，以及 Responses-only 和 ChatGPT 拒绝。ARM64 拒绝分支仍可独立执行，不依赖原生运行时。安装/配置正向用例、启动回落拒绝用例和制备补丁重放用例均已编写。仅 Python AST/JSON、差异检查与制品制造执行；Cargo、测试、供应商程序与实机验收未执行。当前回归入口、精确过滤、私有制品与实际统计边界以 [连接回执](../../docs/dev/acp/model-connection-acceptance/windows/qwen.md) 为准。


## ARM64 等价路径已消除本卡剩余实施阻塞

任务 50 最终改用官方 Node ARM64 ZIP 加四个固定 npm 归档，并对同一五文件补丁固定输入与输出；它已补完整 ARM64 权限树指纹和 Windows 双架构握手回读。复核当前正式路径，Qwen 驱动按已核验 Node/JS 参数工作，不再存在本卡专属的 ARM64 配置差异。已接续打开 ARM64 `session_model` 并改为与 x64 相同的正向回环/拒绝对照，不把仅待原生执行的条件继续记作实施阻塞。

制备入口新增 `--architecture aarch64 --archives <固定输入目录>`，从已有固定来源组装生产安装树；已在 `/tmp/shiju-qwen-windows-managed-arm64-20261203` 实际制造 1,403 文件，并使用生产补丁器重新应用补丁、逐项回读摘要。完整权限指纹为 `64e27560e97f3193b2bd6dc2c1e0c72f98153e18349b037cdab39a1d9123c08b`，无供应商程序执行。ARM64 正式运行时目录为 `qwen-0.26.7-aarch64-model-source-220d2f485696`，Node 入口为 `node-v22.23.4-win-arm64/node.exe`。两个架构声明同一受审补丁，各自完整权限树独立固定；此前未打补丁组件树造成的交叉补丁断点已由这一最终制品路径消除，不再增加无当前需求的共有补丁选择规则。

旧章节中的 pending 制品、1,419 文件原版组件、ARM64 权限或补丁接线缺失均属续办过程记录，以本节、当前合约与连接回执为准。本卡所有运行验证留待统一执行，原生模型请求与测试执行数仍为 0；不得据静态制备或用例编写声称原生连接已通过。


## 收尾：认证用户历史隔离

复核最新提交及共享工作区，`TenantScope.user_id` 在 serde 中跳过，现有历史目录散列只有公司租户、项目和会话，确会让同公司同项目同会话的不同认证用户使用同一目录。已显式加入 `identity.tenant.user_id()`；不回读或迁移缺少用户作用域的旧历史目录。新用例覆盖同租户异用户隔离，以及同一用户在 provider、model、generation 同时轮换后仍复用原目录。检查既有 helper 后未复用 `launch_reference`：其绑定模型、供应商与修订，且序列化 tenant 同样不携带认证用户，不满足持久历史语义；本轮没有扩成共有重构。

主调度已将 x64 完整 1,418 文件树独立核验并保存到 `/Users/xiangmin/.cache/shiju-acp-bound/task134-qwen-windows-x64-20261203`，可优先复用这一持久缓存。临时制备目录与两个架构的补验命令继续见连接回执。本轮仅编写测试，仍未执行 Cargo、测试或实机验收。
