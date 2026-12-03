# 任务 33 · Goose · `goose` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `待回归`
- 目的 完成 `goose` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.57.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

已交付固定 v1.57.0 的独立 Windows 源码补丁与双架构制备入口：受管审批/恢复不再受 Linux 条件限制，私有历史改用当前用户 DACL 和逐级句柄相对路径检查，模型锁在最终载荷固定，恢复替换 MCP 选集。接通 Goose 专属技能挂载的 Windows 回执身份检查，新增 14 项补丁内原生测试、3 项挂载钩子测试与 12 项制备 Python 测试，源码及修改后文件摘要固定在 `patches/acp-model-source/goose/windows-source.json`。

本轮使用 `$do-task-plans-speed`，未运行 Cargo、单元测试、打包或实机；只做源码补丁适配、摘要和语法静态检查。无需等待供应商 ARM64 发行，后续在两个原生 MSVC 主机运行 `build_windows.py` 生成 PE、ZIP、构建回执及 pending 合约片段。两个模型来源保持关闭，不凭源码配方升档。保留本卡为 `待回归`，明确跟踪双架构原生制备/行为验收，以及任务 53 的最终参数、cli_local 主机引用、Windows 技能身份和 MCP 共享入口接线；详细命令与恢复边界见 [Goose Windows 回执](../../docs/dev/acp/windows/goose.md)。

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
