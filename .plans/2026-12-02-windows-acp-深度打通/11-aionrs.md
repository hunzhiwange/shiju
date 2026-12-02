# 任务 11 · aionrs · `aionrs` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `aionrs` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.2.11。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/aionrs.json`。
- 新建本适配器的探针 `scripts/acp_windows/aionrs.py` 与脱敏回执 `docs/dev/acp/windows/aionrs.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/aionrs.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/aionrs.rs`。
- 核查或定向修改 `crates/vw-acp/src/bin/aionrs_acp.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_aionrs.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/aionrs/`。

## 上下文

当前注册命令 `aionrs-acp`，默认参数 `&[]`。macOS 受管桥使用私有 Unix socket 中继隔离 stdio，Windows 还需自己的原生桥制品。

- 仓库对照 [ aionrs.md ](../../docs/dev/acp/mcp-acceptance/aionrs.md)。
- 仓库对照 [ aionrs.md ](../../docs/dev/acp/skill-coexistence/aionrs.md)。
- 仓库对照 [ aionrs.py ](../../scripts/acp_skill_coexistence/aionrs.py)。

## 测试计划

- 在 `scripts/acp_windows/aionrs.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent aionrs --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_aionrs windows_aionrs_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 为两种目标核对配套 aionrs-acp 的构建、位数和入口摘要，利用共用私有 IPC 转交实际工具请求。验证 Read 与 MCP 都能关闭并继续模型续轮；核对桥重连、跨会话身份拒绝及源码重建或配套安装物位置。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 实施回执

官方 0.2.11 发行只提供源码。生产安装首先因双架构合约缺配套桥和引擎的受审制品而拒绝。现有受管桥还依赖 Darwin 沙箱与 Unix socket，第 9 卡 Windows 隔离入口需要引擎经宿主协议请求模型和文件访问。静态依据、最小共享接线和待测命令见 [持久回执](../../docs/dev/acp/windows/aionrs.md)。已补受管拒绝、网关探针和定向测试源码，运行验证均留待统一回归。

### 2026-12-03 接续

按 `do-task-plans-speed` 仅实施，不运行 Cargo、单元测试、打包或实机验收。复查当前共享隔离入口后，仍缺 AionRS 引擎的宿主模型/文件/MCP 协议接线及双架构受审桥和引擎制品，状态保留 `已阻塞`。

本轮修复独占桥的部分受管环境降级：八个专用绑定变量任一存在（含空值）均在 ACP 服务前拒绝，补十六种输入断言与版本诊断正例。共三个 `windows_aionrs_` 测试函数留待统一回归。

已评估直接复用 LPAC 启动器、移植 Darwin 策略及只修 `.exe` 后缀；均不能替代引擎所需的宿主模型、已审批文件和 MCP 请求协议，不采用非隔离回退。冻结共享文件由任务 53 接线：`acp-server/src/aionrs/process.rs`、`mcp.rs` 和 `model-relay-http/src/aionrs_mcp.rs`，需先给出宿主协议契约，本卡再实现配套固定引擎协议补丁。还需 x64/ARM64 受审 ZIP 与摘要、原生验证环境。详见持久回执的接续实施节；本卡实施未齐备，暂不删卡。
