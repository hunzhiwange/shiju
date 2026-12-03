# 任务 33 · Goose · `goose` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `goose` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.57.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

已接入官方 x64 固定安装合约、探针和 3 个单元测试。原版加载只追加 MCP 扩展，且历史审批可绕过主机新决定。深度接入需要可固定的 Windows 补丁制品，上游也缺 ARM64 原生包。两个模型来源保持关闭。补丁移植边界、任务 53 共享接线和未运行项记于 [Goose Windows 回执](../../docs/dev/acp/windows/goose.md)。本轮未运行 Cargo、测试、打包或原生验收。

续查已接入最新网关诊断，补写 x64 原版握手、安装原因及摘要篡改后重装拒绝断言，并为双架构安装与模型来源门禁补 Rust 集成测试。共享工作区仍缺 Windows 安全补丁制品、ARM64 原生包及任务 53 共享接线。运行验证待统一执行。

本轮按 `$do-task-plans-speed` 复查编号卡、持久回执和共享工作区，补齐原版 CLI 两个命令的实际进程架构检查及失败/超时后的脱敏回收回执，新增 4 个 Python 单元测试。未运行 Cargo、单元测试、打包或实机验收。首个实施断点仍是 v1.57.0 Windows 安全补丁和固定双架构原生产物缺失：Darwin 历史校验在非 Unix 拒绝，Linux 会话门禁只在 Linux 启用，不能直接作为 Windows 替代品。需要先移植模型锁、Windows 私有历史校验、扩展选集替换与旧审批拒绝并提供补丁、构建回执和两个架构的 PE 摘要；之后任务 53 接入最终参数、技能与 MCP 共享入口。保留本卡为 `已阻塞`，模型来源继续关闭，完整跟踪见持久回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/goose.json`。
- 新建本适配器的探针 `scripts/acp_windows/goose.py` 与脱敏回执 `docs/dev/acp/windows/goose.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/goose.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/goose.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/goose_access.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/goose.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/goose/`。

## 上下文

当前注册命令 `goose`，默认参数 `&["acp"]`。Darwin 基线支持扩展 stdio，Windows 需确认原生发行及受审构建。

- 仓库对照 [ goose.md ](../../docs/dev/acp/mcp-acceptance/goose.md)。
- 仓库对照 [ goose.md ](../../docs/dev/acp/skill-coexistence/goose.md)。
- 仓库对照 [ goose.py ](../../scripts/acp_skill_coexistence/goose.py)。

## 测试计划

- 在 `scripts/acp_windows/goose.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent goose --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_goose_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 验证固定发行的 CLI 与配置优先级、Provider/模型锁、扩展发现、原生 tree 和 MCP 同轮。测恢复后的撤除与显式禁止工具；安装入口不进入交互配置。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
