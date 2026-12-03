# 任务 44 · Kimi Code CLI · `kimi` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `kimi` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 2.5.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/kimi.json`。
- 新建本适配器的探针 `scripts/acp_windows/kimi.py` 与脱敏回执 `docs/dev/acp/windows/kimi.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/kimi.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/kimi.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/kimi_access.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/kimi/`。

## 上下文

当前注册命令 `kimi`，默认参数 `&["acp"]`。原生 stdio 可挂载，Windows 的 TOML、目录权限和登录入口是独立断点。

- 仓库对照 [ kimi.md ](../../docs/dev/acp/mcp-acceptance/kimi.md)。
- 仓库对照 [ kimi.md ](../../docs/dev/acp/skill-coexistence/kimi.md)。
- 仓库对照 [ kimi.py ](../../scripts/acp_skill_coexistence/kimi.py)。

## 测试计划

- 在 `scripts/acp_windows/kimi.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent kimi --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kimi_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 保持整数限额和基线模型绑定，通过私有 TOML 与设备/订阅能力现状验证 cli_local 与 session_model。执行官方读取、MCP、拒绝与恢复，分别回证模型认证失败和无静默回退。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速模式回执

共享提交 `cdbd137ec0` 已解除单文件 PE 安装阻塞。本卡已接入两架构固定安装与发现，并补冷装、幂等、篡改拒绝及原版握手探针。剩余实施阻塞是 Windows 内置模型启动。原版启动和设备登录需绑定固定 EXE 并禁止自更新，受管启动仍需共享 DACL、技能挂载门禁和子进程隔离。两种模型来源继续关闭。静态依据、任务 53 最小接线及待验范围见[持久回执](../../docs/dev/acp/windows/kimi.md)。Cargo、单元测试、打包及实机验收均未运行。

## 2026-12-03 接续快速实施

- 已实际补齐本 key 的 Windows 私有目录和 TOML 安全读写：复用共享 DACL/所有者/重解析点边界，读写期间持有目录与祖先句柄，拒绝非私有或多硬链接配置，写入前和原子发布后核查凭证文件。未修改共享文件及 Windows 能力合约。
- 已编写独占 `kimi_windows_tests.rs` 的 7 项用例，覆盖状态目录、中文路径、配置替换、整数和模型绑定、技能冲突、硬链接、配置目录冒充、junction 与来源关闭。按快速模式未运行 Cargo、单元测试、打包、实机验收，执行用例数 0。
- 首个生产断点仍为合约 `cli_local=false/session_model=false`；受管启动下一断点为 `profile.rs::new_for_agent` 的 GLM 白名单。本次可行替代已落实独占 DACL/配置路径；原版安装诊断保留，未将 Linux 专用补丁当成 Windows 隔离。
- 任务 53 所需共享实现：绑定同一固定 EXE 的原版启动和 `acp --login`，同步禁用自更新；受管私有启动入口与技能门禁接线；证明 relay token/启动引用不进入 MCP、终端、降级子进程的 Windows 隔离。缺该隔离实现及 x64/ARM64 原生环境回执，仍为 `已阻塞`，保留本卡。
- 统一回归命令：`py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kimi_`，之后按原探针执行双架构网关深度验收；不重复 Cargo check。完整交接写入持久回执。

## 任务 53 提交 `9b8214f5a` 后接续

- GLM 白名单断点已消除：共享私有启动目录、状态根句柄及外部环境门禁已经接入 Kimi。本次在本 key 驱动写状态之前补固定 Windows EXE 安装身份校验，并添加 3 项 Rust 用例；未改共享文件或来源合约。
- 原版探针补 Git Bash 身份边界：通过既有 `KIMI_SHELL_PATH` 要求显式绝对 `bash.exe`，拒绝重定向与异构 PE，记录映像摘要；版本和诊断使用相同的路径、私有 Home 和强制禁用自更新环境。新增 3 项 Python 用例并扩展正例。本轮未执行 Cargo、单元测试、打包或实机验收。
- 首个产品断点仍为 `cli_local=false/session_model=false`。首个未实现宿主能力为终端认证执行：当前 `auth.rs` 仅处理凭据认证；供应商首类声明在现有参数后追加 `--login`，旧声明则以 `process.argv[1]` 和 `['login']` 构造入口，不能当成固定 PE 登录身份的证据。已查验固定源码并在持久回执给出位置及共享执行器的精确约束，未运行登录。
- 已尝试可行替代：共享启动边界复用已落地，驱动入口加固及原版诊断的固定 Bash 已落实；没有跨任务实现通用终端认证，也没有用 Linux 补丁替代 Windows 子进程隔离。仍需任务 53 的固定 EXE 登录执行、生产 Git Bash 身份/权限接线、原生子进程令牌/启动引用隔离，以及双架构原生证据。保留 `已阻塞` 和两种模型/技能门禁。
- 后续统一回归沿用上述定向 Rust/Python/Windows 命令；运行原版探针前需在授权 Windows 主机将 `KIMI_SHELL_PATH` 设为对应架构官方 Git Bash 的绝对路径。缺少时准确失败 `kimi_git_bash_identity_unavailable`，具备该输入后仍保留深度模型启动未就绪终态。

## 扩大实施范围：生产原生登录已接线

- 新增 Kimi 专属 `POST/GET/DELETE /v1/agent-apps/auth/kimi/windows-terminal[/{id}]` 及管理客户端方法，共享 DTO 只接收区域枚举，不接收供应商命令、参数、路径、环境或凭据。真实宿主组合使用 `provider_user` 绑定网关凭据与用户，避免公司级 tenant middleware 重置用户 ID；状态和输出按用户/租户/实际主机绑定。
- 生产执行器从既有注册表核验固定 Kimi EXE，持有映像及祖先句柄，构造精确 `acp --login --region <枚举>`；Bash 仅取宿主预先审核的路径与摘要配置（`KIMI_SHELL_PATH`、`SHIJU_KIMI_GIT_BASH_SHA256`），核对 PE/架构/摘要并拒绝重解析点。登录运行使用 `env_clear`、私有 DACL 状态、独占锁和禁用更新环境；不继承模型 token，不代填认证输入。
- 复用 `WindowsJob`，覆盖结束、取消、超时和回收失败。挑战输出仅在发起者会话内存保存；取消立即清空/屏蔽，结束或超时清空，后到输出不能恢复；响应 no-store，不记录终端历史、遥测或日志。最多 16 KiB/十分钟，终态只保留无挑战元数据一分钟。
- 编写 17 项独立测试，包含客户端正向三步线协议、当前用户读取、跨用户/租户/主机拒绝、UTF-8 分块、有界输出、真实无害 Windows Job 退出/取消/超时、独占锁、映像摘要及宿主用户认证接线。按快速模式均未执行；仅格式化新增文件，不运行 Cargo、打包或实机，不发布。
- 首个未实现的宿主能力不再是终端登录执行，而是原版会话对该私有认证状态的受审复用，以及任务 53 的 Windows 模型子进程令牌隔离；完整 Git 依赖身份、双架构原生授权和回收回执仍缺。保留 `已阻塞`、两种模型及技能门禁；持久回执列出真实入口、宿主所需最少配置与统一回归命令。
