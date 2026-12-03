# 任务 46 · OpenCode · `opencode` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `opencode` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.19.5。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/opencode.json`。
- 新建本适配器的探针 `scripts/acp_windows/opencode.py` 与脱敏回执 `docs/dev/acp/windows/opencode.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/opencode.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/opencode.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/opencode_sandbox.rs`。
- 核查或定向修改 `crates/vw-acp/tests/opencode_resolution.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/opencode/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["opencode-ai@latest", "acp"]`。Windows 注册能查找 opencode.exe，Darwin 受审包含技能扫描修补。

- 仓库对照 [ opencode.md ](../../docs/dev/acp/mcp-acceptance/opencode.md)。
- 仓库对照 [ opencode.md ](../../docs/dev/acp/skill-coexistence/opencode.md)。
- 仓库对照 [ opencode.py ](../../scripts/acp_skill_coexistence/opencode.py)。

## 测试计划

- 在 `scripts/acp_windows/opencode.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent opencode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_opencode_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 区分 npm wrapper 与目标 opencode.exe，核验固定版本及私有 opencode.json、CLI 登录和模型隔离。复验原版/受管的默认 MCP、官方读取、同名、撤除及恢复；补私有 Skill 根优先级。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 本轮执行记录

双架构固定版 ZIP 的摘要、原生 PE 与 npm 目标二进制已静态核对。生产安装与发现合约、独立探针和单元测试已编写。

首个实现断点为上游 ACP 内部 HTTP 服务默认无需认证，生产宿主尚缺按进程注入一次性凭据的接线。Windows 私有模型目录和受限工具边界也未接通。保持两个模型来源关闭，将静态依据、最小接线与复跑入口交给任务 53。 [持久回执](../../docs/dev/acp/windows/opencode.md)

本轮未运行 Cargo、单元测试、打包或 Windows 实机验收。

复查任务 53 的 `f1695da496`、Linux OpenCode 的 `886ceb1f76` 与 Windows 单文件安装的 `cdbd137ec0`。已补原版 ACP 协商探针和独立单测，记录模型来源拒绝、协议声明和 Job 回收。生产认证接线、私有模型 profile 和支持 OpenCode 回环的受限入口仍缺，状态保持 `已阻塞`。固定发行沿用既有静态证据，运行验证留待统一执行。

### 2026-12-03 快速续接

使用 `do-task-plans-speed`，复查当前共享工作区、持久回执与生产路径。独占驱动新增 Windows 完整监听参数校验，与双架构合约一致，拒绝外网监听、固定端口、mDNS 与追加覆盖；Unix 参数保持原行为。私有状态目录复用现有 Windows DACL/所有权/重解析点校验，拒绝已有不安全目录，不修补或覆盖原权限。新增独立 `opencode_windows_tests.rs`，编写 5 个测试覆盖参数合约与拒绝、私有历史保留、继承 ACL 拒绝、文件占位拒绝及能力关闭。

首个断点仍在冻结共享文件 `acp-client/src/client/process.rs::spawn_child_at`：最终子进程环境尚无 OpenCode 进程专属认证注入。可行替代已落地到本 key 驱动的参数和私有目录保护；不把密码写入配置，不复用探针临时凭据、不放宽认证或隔离。共享 `model_source/profile.rs::new_for_agent` 仍只允许 GLM，Windows 管理员策略和受限工具边界也缺受审实现，故不能开放两个模型来源。需任务 53 按公共归属完成上述接线，并提供支持内部回环服务及必要原生工具的受审 Windows 执行边界；后续在授权的 x64/ARM64 Windows 主机统一验证。无需新增供应商账号即可继续共享代码实施，真实模型验收仍需既有授权账户。

状态保持 `已阻塞`，实施未齐备，保留本卡。按本轮指令未运行 Cargo、单元测试、打包或实机验收，新增测试实际执行数为 0。统一复跑命令见持久回执；本轮仅做定向差异和补丁空白检查。
