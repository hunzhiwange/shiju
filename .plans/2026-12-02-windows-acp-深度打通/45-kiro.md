# 任务 45 · Kiro · `kiro` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `kiro` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 3.0.0 V3。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json`。
- 新建本适配器的探针 `scripts/acp_windows/kiro.py` 与脱敏回执 `docs/dev/acp/windows/kiro.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/kiro.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/kiro.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/kiro/`。

## 上下文

当前注册命令 `kiro-cli`，默认参数 `&["acp"]`。Windows 已有单独 PowerShell 发现，受管模型驱动使用固定 V3 和 CLI 认证。

- 仓库对照 [ kiro.md ](../../docs/dev/acp/mcp-acceptance/kiro.md)。
- 仓库对照 [ kiro.md ](../../docs/dev/acp/skill-coexistence/kiro.md)。
- 仓库对照 [ kiro.py ](../../scripts/acp_skill_coexistence/kiro.py)。

## 测试计划

- 在 `scripts/acp_windows/kiro.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent kiro --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kiro_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 核对清洁 PATH 与已装 CLI 的查找优先顺序、V3 实际 Node/引擎身份和授权。运行 Power 与 MCP 同轮、检查 load 前权限及空参数终端转发。登录失败、错误引擎及尝试运行时覆盖都应有明确回执。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 实施断点

- x64 3.0.0 官方 MSI 与唯一原生入口已固定。共享生产安装支持 ZIP 和固定单文件 PE，仍不支持 MSI，MSI 的私有提取和固定入口发布需任务 53 接线。当前已写候选与网关拒绝探针及测试，合约保持 `pending`。
- ARM64 的供应商固定制品地址返回 403，官方安装脚本和所查发布清单仅列 x64。需同版原生制品或受审的源码构建。
- [持久回执](../../docs/dev/acp/windows/kiro.md) 记录静态依据、最小修复和双架构复跑命令。本轮未运行 Cargo、单元测试、打包或实机验收。
- 复查共享工作区仍缺 x64 MSI 托管入口及 ARM64 候选，生产门控继续保留。已补原版 x64 诊断及安装原因字段的测试，运行验证留待统一回归。

## 2026-12-03 接续结果

- 状态仍为 `已阻塞`，保留本卡。已复查当前共享安装器和持久回执；直接 PE 发布无法处理现有 MSI/CAB，Darwin 固定补丁不能作为 Windows V3 身份，不能安全开放生产合约。
- 已修复独占技能扫描器的环境覆盖检查，按 Windows 大小写规则拒绝原四项及 `KIRO_AGENT_CONFIG_DIR`、`ASBX_KIRO_MANDATORY_MCPS`，拒绝发生在环境变更之前。新增两项独立单元测试，保留网关生成的模型目录环境。
- 首个断点：x64 仍缺受审 MSI 数据提取与入口发布（任务 53 共享归属），之后还缺 Windows V3 实际 Node/引擎与补丁身份；ARM64 仍缺固定原生制品。已评估现有单文件 PE 分支和 Darwin 补丁，两者不能替代所缺输入。
- 所需外部输入：任务 53 MSI 接线、供应商同版 ARM64 原生制品或受审构建，以及原生 Windows V3 提取观测；双架构实机和已授权账号证据仍缺。
- 本轮按快速执行约定未运行 Cargo、单元测试、打包或实机。统一回归补 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kiro_skill_`，其余复跑入口见持久回执。
