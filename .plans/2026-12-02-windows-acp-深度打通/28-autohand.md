# 任务 28 · Autohand Code · `autohand` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`，Windows 受管模型及宿主选集、MCP 审批接线依赖任务 53。双架构原生安装与 `cli_local` 已接线，待统一回归。
- 目的 完成 `autohand` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.9.11。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/autohand.json`。
- 新建本适配器的探针 `scripts/acp_windows/autohand.py` 与脱敏回执 `docs/dev/acp/windows/autohand.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/autohand.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/autohand.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_autohand.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/autohand/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "autohand-cli@0.9.11", "--acp"]`。现有 Windows 安装命令设定跳过额外组件，驱动的私有选模源码已共享。

- 仓库对照 [ autohand.md ](../../docs/dev/acp/mcp-acceptance/autohand.md)。
- 仓库对照 [ autohand.md ](../../docs/dev/acp/skill-coexistence/autohand.md)。
- 仓库对照 [ autohand.py ](../../scripts/acp_skill_coexistence/autohand.py)。

## 测试计划

- 在 `scripts/acp_windows/autohand.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent autohand --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_autohand_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 验证固定 npm 的本机安装行为和组件安装控制，运行 native Code Mode 搜索及调用；将显式直出选项的结果和默认流程分开取证，保留已设项目名单及明确拒绝。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

已静态核对上游双架构 ZIP、PE 架构与入口摘要，接入生产原生安装器。第一个受管能力断点在 `managed_runtime/windows.rs::verify_launch` 的制品能力门禁，后续受限于仅允许 GLM 的私有启动目录和仅开放 Darwin arm64 的 AutoHand 选集及审批接线。最小共享修复、供应商/npm 对照及验证缺口见 [Windows 持久回执](../../docs/dev/acp/windows/autohand.md)。本轮未运行 Cargo、单元测试、打包或原生验收。

再次复核共享工作区，单文件 PE 安装和 stdio 验收夹具已可用，仍缺可承载现有受审补丁的 Windows 制品入口及私有模型目录、审批投影接线。已补写原版默认与直出握手对照，以及正式网关默认 `cli_local` 回环和 Code Mode 搜索结果续轮断言。运行验证待统一执行。

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 2026-12-03 续接记录

- 状态仍为 `已阻塞`：复查当前共享工作区，Windows 私有模型目录仍只准入 GLM，双架构 AutoHand 合约仍只发布 `cli_local`。首个实施断点是缺少可承载现有 JS 边界补丁的受审 Windows 制品。
- 已独立补写默认 Code Mode 的 `tool_search` → `run_tool_script` → 私有文件实际读取 → 原调用 ID 结果续轮断言，以及独立正负单元测试。固定 npm 本地缓存版本和入口摘要与现有回执一致，供应商源码确认调用和结果格式。没有改共享门禁、合约能力或其他会话文件。
- 已尝试的替代核对：单文件 PE 安装器不能应用 npm JS 补丁；仅扩大私有目录准入不能补齐 Bun PE 的模型、选集和审批消费者。所需输入为任务 53 的受审 Windows Node/依赖入口或双架构补丁 ZIP，以及对应私有模型与审批接线，不能以当前原版 PE 替代。
- 按 `$do-task-plans-speed` 未运行 Cargo、单元测试、打包或实机验收，验证留待统一回归；本轮有效运行数 0。后续命令沿用本卡和持久回执。实施断点尚存，保留编号卡，不宣称实施齐备。
