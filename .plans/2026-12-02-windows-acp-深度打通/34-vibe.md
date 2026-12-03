# 任务 34 · Mistral Vibe · `vibe` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `vibe` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 3.0.4。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/vibe.json`。
- 新建本适配器的探针 `scripts/acp_windows/vibe.py` 与脱敏回执 `docs/dev/acp/windows/vibe.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/vibe.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/vibe.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/vibe_access.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/vibe.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/vibe/`。

## 上下文

当前注册命令 `vibe-acp`，默认参数 `&[]`。Python/uv 与隔离状态存在平台差异，历史 v2 直出影响默认程序化发现。

- 仓库对照 [ vibe.md ](../../docs/dev/acp/mcp-acceptance/vibe.md)。
- 仓库对照 [ vibe.md ](../../docs/dev/acp/skill-coexistence/vibe.md)。
- 仓库对照 [ vibe.py ](../../scripts/acp_skill_coexistence/vibe.py)。

## 测试计划

- 在 `scripts/acp_windows/vibe.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent vibe --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_vibe_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 固定 Python/uv 和 3.0.4 私有状态，保留现有租户工具政策与默认程序化发现；测原生搜索和 MCP、同名、load 撤除以及 Windows 长路径下的 venv。验证实际工具结果进入下一次模型请求。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速实施回执

已固定 3.0.4 的 x64 ZIP 和 wheel、ARM64 源码，已编写验收探针和独立单测。x64 的受管生产入口受冻结共享路径与 Python 接线阻塞。ARM64 尚缺原生制品及完整的受审依赖构建。任务 53 的最小修复与回归命令见[持久回执](../../docs/dev/acp/windows/vibe.md)。Cargo、单测、打包和 Windows 实机均未运行。

复查已补写 x64 固定原包的私有启动对照。共享诊断可复用，受管 ZIP 和 DACL 门禁仍在，现有会话绑定补丁还依赖 Windows 不提供的 Unix 文件 API。ARM64 原生制品缺口仍按既有证据保留。原版探针与单测均待统一运行。

2026-12-03 按 `do-task-plans-speed` 接续：已把七个原版源码的 LF 摘要和绑定模块必须缺失的基线加入独占 Windows wheel 合约，探针实际消费并拒绝缺文件、别名和篡改；新增八组单测场景及回执字段。未运行 Cargo、单测、打包或实机验收。当前共享 ZIP 内部空格、`.pyd` 引擎和私有状态门禁仍在，按冻结归属留给任务 53。私有探针解压可作为原版对照，但无法替代生产安装；wheel 替代路径仍缺固定 Python/uv、完整依赖和 Windows 安全绑定。首个生产断点仍是 x64 安装发现；ARM64 仍缺受审原生制品和完整依赖构建。需任务 53 交付上述共享能力，以及各架构受审制品与原生环境，故保留本卡 `已阻塞`。


### 扩大授权后的实施接续

已接通固定 x64 官方 ZIP 的生产冷装与发现，完整 423 文件和 101 个 PE 映像参与校验。专属系统 PowerShell 安装器复用私有目录、安装锁、Job 和原子发布，不依赖 PATH Python/uv，也不改 Kiro 使用的共享安装格式。Windows 会话绑定专属补丁已消除 Unix UID/no-follow 假设，原样复用 Grok 私有 IO；Rust 宿主接线创建受保护会话历史目录，供应商侧持续固定文件和路径。添加独立 Rust 与 Python 单元测试，探针改走 x64 正式冷装/发现/幂等/篡改路径。

本轮未运行 Cargo、单元测试、PowerShell、打包或实机。x64 首个断点已推进至完整受管补丁制品：官方冻结包不能直接消费源码覆盖，需将固定 wheel、覆盖、固定 CPython 与完整依赖锁组装后核验；已提供专属覆盖制备入口，未擅自解析或安装未锁依赖。ARM64 仍缺原生发行和完整依赖构建。原包安装先保留，双架构模型/工具/技能门槛保持关闭，故本卡仍为 `已阻塞`。x64 后续实施是固定完整依赖并组装补丁运行时，不能把它当成已完成；ARM64 另需原生依赖构建与原生架构验证环境。代码和恢复命令详见持久回执。
