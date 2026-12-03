# 任务 35 · Hermes Agent · `hermes` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `hermes` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.19.0 / MCP SDK 1.26.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/hermes.json`。
- 新建本适配器的探针 `scripts/acp_windows/hermes.py` 与脱敏回执 `docs/dev/acp/windows/hermes.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/hermes.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/hermes.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/hermes_access.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/hermes/`。

## 上下文

当前注册命令 `hermes`，默认参数 `&["acp"]`。原版缺 MCP extra 时可握手但提前退出挂载注册，受管状态涉及多个目录。

- 仓库对照 [ hermes.md ](../../docs/dev/acp/mcp-acceptance/hermes.md)。
- 仓库对照 [ hermes.md ](../../docs/dev/acp/skill-coexistence/hermes.md)。
- 仓库对照 [ hermes.py ](../../scripts/acp_skill_coexistence/hermes.py)。

## 测试计划

- 在 `scripts/acp_windows/hermes.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent hermes --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_hermes_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 锁定 Hermes 及 MCP extra，验证固定 Python 环境与 HOME/缓存隔离。实际运行官方读与 MCP、同进程恢复并撤除，检查依赖缺失、终端取消和非法状态路径的诊断。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 本轮实施交接

- 首个生产断点是两架构均缺可交给现有独立 ZIP 安装器的受审 Hermes 环境。x64 已固定主要候选。ARM64 另缺 Hermes 0.19.0 所需的原生 pywinpty 2.x wheel。现有模型历史补丁和受限启动依赖 POSIX 与 Darwin，Windows 私有状态、技能和撤权尚缺生产接线。
- 已固定候选输入并编写网关拒绝及摘要核验探针和单元测试。任务 53 的共享接线、最小修复和原生复验缺口记录在 [Hermes Windows 回执](../../docs/dev/acp/windows/hermes.md)。
- 快速模式下未运行 Cargo、单元测试、打包或实机探针。后续取得完整依赖与受审运行时后，按回执命令分别在 x64 和 ARM64 复验。

- 续查确认共享 stdio 夹具、Windows 平台回读修正和单文件 PE 安装入口已落地。仍缺两架构完整 Hermes 运行时 ZIP 与逐文件锁，ARM64 还缺原生终端依赖；模型私有目录、历史与隔离接线仍待补。已补 Hermes 的 PE 架构、网关回读及技能环境变量冲突用例，未运行验证。

## 2026-12-03 快速续接

- 已使用 `do-task-plans-speed`，复查当前共享工作区、合约、持久回执和驱动。仅修改本 key 文件，未修改冻结共享接线或其他会话变更。
- 修复本 key 驱动自身的 Windows 缺口：`configure` 在任何模型配置和凭据写入前明确拒绝缺失受审运行时与私有状态隔离的启动。补独立 Windows 用例，检查合法与非法端点下无环境/参数变更、无配置文件或新增目录项，并覆盖目录释放；这些断言均未执行。
- 首个生产断点未变：双架构缺完整受审独立 ZIP 和传递依赖/逐文件锁，ARM64 另缺固定版本兼容的原生终端 wheel。检查现有候选与单文件 PE 安装入口后，确认无法用部分 wheel、PATH Python、在线无锁解析或 x64 仿真安全替代。仍需提供两架构完整受审运行时和 ARM64 终端依赖的固定构建输入；随后才能完成本 key 的历史 DACL、HOME/缓存隔离与受限进程接线。
- 本轮未执行 Cargo、单元测试、打包或实机验收；测试命令沿用本卡与持久回执，留待统一回归。因真实实施阻塞仍保留本卡为 `已阻塞`，不升档能力。
