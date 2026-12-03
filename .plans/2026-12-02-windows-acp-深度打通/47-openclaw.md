# 任务 47 · OpenClaw · `openclaw` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `openclaw` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 2026.10.10。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/openclaw.json`。
- 新建本适配器的探针 `scripts/acp_windows/openclaw.py` 与脱敏回执 `docs/dev/acp/windows/openclaw.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/openclaw.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/openclaw.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/openclaw_sandbox.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/openclaw/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["openclaw", "acp"]`。原版 ACP 曾拒会话 MCP，受管路径使用会话独占网关。

- 仓库对照 [ openclaw.md ](../../docs/dev/acp/mcp-acceptance/openclaw.md)。
- 仓库对照 [ openclaw.md ](../../docs/dev/acp/skill-coexistence/openclaw.md)。
- 仓库对照 [ openclaw.py ](../../scripts/acp_skill_coexistence/openclaw.py)。

## 测试计划

- 在 `scripts/acp_windows/openclaw.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent openclaw --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_openclaw_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 用固定 Windows 进程验证专属网关端口、stdio 进程树、原生权限与现有完全访问前置要求。分别验证拒绝路径、工具名单能落实的范围、重启和清除状态；不把共享系统网关当成验收通道。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速模式回执

- 已提交双架构候选合约、门禁探针和测试 `7ecd3b373`。Windows MCP 工具名单门禁及测试模块声明已从 Linux 提交移出，见 `8c3564b6c2`。
- 两架构均缺完整受审 ZIP，生产安装保持关闭。独占 Gateway 的 Windows 私有状态和进程隔离仍缺生产接线。任务 53 的静态依据、最小修复和验证缺口见 [持久回执](../../docs/dev/acp/windows/openclaw.md)。
- 本轮仅核对静态制品和源码。Cargo、单元测试、打包及实机验收均未运行。

## 共享工作区复查

- 已在 `815d22908` 提交安装菜单、带 ID 报告、进度和取消的拒绝断言及单元测试。现有 Windows 私有目录与 Job Object 可复用，OpenClaw 仍缺完整的受审 ZIP 和独占 Gateway 生产接线。具体 API、最小改动和原生验证范围见 [持久回执](../../docs/dev/acp/windows/openclaw.md)。
- 驱动门禁差异属于复查前的暂存改动，保留在共享工作区。本轮未运行 Cargo、单元测试、打包或实机验收。

## 2026-12-03 快速接续

- 使用 `do-task-plans-speed`，仅实施与编写测试。当前主线已含 Windows MCP 名单门禁及测试模块注册，不再重复接管。
- 在本 key 驱动接入 Windows 状态树的 `DirectoryGuard::open_private`，验证现有私有根并持有各级句柄，创建/验证命名空间和按租户、项目、会话计算的持久目录；不修改既有 ACL。新增四个 `windows_openclaw_state_` 用例，覆盖历史复用、隔离和 ACL/文件/junction 拒绝。
- 实施仍阻塞：双架构无完整受审 ZIP；共享 `profile.rs` 仅允许 GLM 的 Windows 启动目录，`gateway.rs` 非 Unix 拒绝独占 Gateway；Node/脚本候选入口尚未与固定驱动入口对齐。共享修改归任务 53，细节及替代路径写入持久回执。
- 已评估直接 npm、已有 PATH/npx 和共享 Gateway：前者缺完整依赖闭包与固定文件清单，后两者不满足固定身份及会话独占要求，均未用于放开门禁。
- 所需外部输入：双架构受审 ZIP、URL/摘要/逐文件清单；任务 53 完成固定入口、私有启动目录及 Job Object 专属 Gateway 接线。继续保留本卡 `已阻塞`，不删卡、不升档。
- Cargo、单元测试、打包和实机验收均未运行，验证留待统一执行；运行命令沿用上方槽位过滤 `windows_openclaw_` 和本 key 的 Windows 探针。有效原生用例仍为 0。
