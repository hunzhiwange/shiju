# 任务 14 · VT Code · `vtcode` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `vtcode` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.183.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/vtcode.json`。
- 新建本适配器的探针 `scripts/acp_windows/vtcode.py` 与脱敏回执 `docs/dev/acp/windows/vtcode.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/vtcode.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/vtcode.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/vtcode.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_vtcode.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/vtcode/`。

## 上下文

当前注册命令 `vtcode`，默认参数 `&["acp"]`。macOS 受审相邻 vtcode-acp 和硬编码摘要不能供 Windows 使用。

- 仓库对照 [ vtcode.md ](../../docs/dev/acp/mcp-acceptance/vtcode.md)。
- 仓库对照 [ vtcode.md ](../../docs/dev/acp/skill-coexistence/vtcode.md)。
- 仓库对照 [ vtcode.py ](../../scripts/acp_skill_coexistence/vtcode.py)。

## 测试计划

- 在 `scripts/acp_windows/vtcode.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent vtcode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_vtcode_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 审查固定 Windows 原包和配套补丁制品，保持宿主放置校验。验证 stdio 经受控 HTTP 桥、官方读、逐次批准、DenyAll 和挂载重启时的历史绑定，故意使用错误架构入口验证失败。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

本轮静态核对并接入了 x64 官方原包的受管安装，补齐能力门禁测试和网关负例探针。固定版缺少 ARM64 官方制品，x64 原包的 `session/new` 忽略 `mcpServers`，现有 VT Code 受管驱动也缺 Windows 隔离桥与技能投影接线。两个 Windows 模型来源均保持关闭。需取得审查后的双架构补丁制品并接通隔离桥。静态证据及任务 53 接手项见 [VT Code Windows 回执](../../docs/dev/acp/windows/vtcode.md)。Cargo、单元测试、原生验收和打包均留待统一回归。

再次复查共享工作区，任务 52 只增加安装与会话诊断。Windows 请求私有目录仍仅开放 GLM，LPAC 启动层没有 VT Code 模型和 MCP 桥，工作区仍缺双架构补丁制品。已在独占驱动补拒绝路径和单元测试，并在探针补外架构入口对照。保留 `已阻塞`，本次仅静态核对。

2026-12-03 按 `do-task-plans-speed` 续接：共享 controls 已清除 Windows 历史版本及平台标签，本卡探针追加回归断言；修复过期拒绝文案、补全选模负例、安装下载超时和私有配置根，并补原版版本/进程架构/网关握手/回收观测与独立 Python 单元测试。未运行 Cargo、单元测试、打包或实机验收，命令与详细说明见持久回执。首个实施断点仍是 x64 固定原包缺会话 MCP，以及缺 Windows 双架构受审补丁制品和请求绑定模型/MCP 桥。固定源码及现有补丁可作后续构建输入，但本轮构建禁令下不能生成可审核制品，Unix 传输不能直接作为 Windows 实现，普通进程直连不满足隔离门禁。所需外部输入为任务 53 的 Windows 私有桥、技能投影接线及双架构补丁 ZIP/入口摘要/来源，之后再做统一原生回归。保留 `已阻塞`，不删除编号卡，不扩大能力。
