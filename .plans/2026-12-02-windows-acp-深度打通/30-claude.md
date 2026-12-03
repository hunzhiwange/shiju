# 任务 30 · Claude Code · `claude` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `claude` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.26.0 / SDK 0.2.96 / Code 2.1.96；原生 Messages 另审 0.31.0。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/claude.json`。
- 新建本适配器的探针 `scripts/acp_windows/claude.py` 与脱敏回执 `docs/dev/acp/windows/claude.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/claude.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/claude.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/claude/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@agentclientprotocol/claude-agent-acp@^0.26.0"]`。SDK、适配器与引擎各有版本，Windows 需验证受审链、原生 Messages 与兼容路由。

- 仓库对照 [ claude.md ](../../docs/dev/acp/mcp-acceptance/claude.md)。
- 仓库对照 [ claude.md ](../../docs/dev/acp/skill-coexistence/claude.md)。
- 仓库对照 [ claude.py ](../../scripts/acp_skill_coexistence/claude.py)。

## 测试计划

- 在 `scripts/acp_windows/claude.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent claude --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_claude_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 核对三层版本及 Windows 启动所需依赖，分别验证 0.26.0 已审兼容与 0.31.0 原生 Messages 的目标路径。测试同一 ID 上的工具续轮、用户/项目权限、私有 HOME 和登录失效；旧上下文 422 路径有负向回执。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 当前实施回执（2026-12-03）

官方组件安装子项已实现，待统一回归。复用 `9010064a0` 的生产组件入口，仅修改本 key 合约、探针、独立冻结脚本/测试及回执，不修改共享安装器。

- 从官方 ACP v0.31.0 提交 `84e05eecc51f354a35205f7b3f9ab6caf0699927` 获取原始 package-lock.json，固定原字节 SHA-256；从锁构造完整生产依赖闭包，不解析活动版本或执行 npm/生命周期脚本。
- 两架构均固定 ACP 0.31.0 / SDK 0.2.119 / Code 2.1.119 / Node 22.22.3，每架构 101 个官方组件、4,942 个文件、99 个 npm 包。保留原始嵌套 SDK 0.81.0 路径，排除开发依赖及七个非目标平台引擎；固定归档和逐文件摘要、PE 架构、入口及许可文件。
- 两架构合约改为 reviewed，网关直接下载官方组件并仅在用户网关私有目录组装，无需重新分发。固定 Node 加一个绝对 JS 参数；模型、登录、企业配置、工具和技能门禁未放开。
- 探针改为安装/发现/完整身份/幂等正向路径，随后验证模型来源仍被拒绝。补写真实生产组件安装函数的本地无害夹具单测及锁闭包、平台、完整性、入口和篡改用例。

**未完成项与首个断点**：安装缺口已解除，深度能力仍缺 Claude 的 Windows 私有状态、企业策略和精确 Node/引擎启动绑定；现有共享 profile 未允许 Claude，驱动 Windows 策略路径仍指向 /etc。遵照本轮不放开相关门禁的要求，不以原始安装身份替代运行能力证据。本卡保留 `已阻塞`；安装子项待统一回归，完整证据和命令见 [Claude Windows 回执](../../docs/dev/acp/windows/claude.md)。

本轮仅静态读取官方源、生成合约及检查 Python 语法/差异空白；未运行 Cargo、单测、安装、打包、供应商程序或 Windows 实机，实际运行用例 0。后续需要 Windows 私有状态/企业策略接线及 x64/ARM64 原生回归，不再需要外部提供 Node 多包锁或重打包下载地址。
