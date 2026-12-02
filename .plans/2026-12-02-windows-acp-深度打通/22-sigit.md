# 任务 22 · siGit Code · `sigit` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `sigit` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.7.10。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/sigit.json`。
- 新建本适配器的探针 `scripts/acp_windows/sigit.py` 与脱敏回执 `docs/dev/acp/windows/sigit.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/sigit.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/sigit.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_sigit.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/sigit/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@smbcloud/sigit@1.7.10", "--acp"]`。受审挂载显式依赖 macOS，历史 stdio 继承过环境并有分派失败。

- 仓库对照 [ sigit.md ](../../docs/dev/acp/mcp-acceptance/sigit.md)。
- 仓库对照 [ sigit.md ](../../docs/dev/acp/skill-coexistence/sigit.md)。
- 仓库对照 [ sigit.py ](../../scripts/acp_skill_coexistence/sigit.py)。

## 测试计划

- 在 `scripts/acp_windows/sigit.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent sigit --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_sigit_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 迁移到公共 Windows 隔离执行与受审包验证，覆盖进程环境隔离、只读索引提醒、文件工具无旁路、拒绝后零执行与取消。验证确实支持的 load/resume，记录任何同 ID 恢复缺口。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

2026-12-02 快速执行。提交 `b22960a2e2` 固定了双架构官方 EXE 的身份，补齐 Windows 私有状态目录校验、网关拒绝探针及定向测试。生产入口的首个预期断点为缺少受审制品。原版缺少宿主回退约束，现有补丁也缺少 Windows MCP 隔离和技能投影接线。任务 53 所需的静态依据、最小修复和双架构复验命令见 [持久回执](../../docs/dev/acp/windows/sigit.md)。本轮未运行 Cargo、单元测试、打包或原生验收。

同日复查。共享提交 `cdbd137ec0` 已提供固定单文件 PE 安装，`f1695da496` 已移除 Windows 的历史 Darwin 验证字段。提交 `8a1e7defb5` 补写原版版本对照、安装和能力回读断言、原版 PE 启动拒绝测试。仍缺带宿主边界补丁的 x64、ARM64 原生制品，以及该入口的私有启动目录、MCP 和技能接线。保留本卡。未重新查询或下载固定发行，未运行验证。


2026-12-03 按 `$do-task-plans-speed` 接续。新增本 key 独占的
`patches/acp-model-source/sigit/build_windows.py`、`windows-candidate.json` 与
`scripts/tests/test_sigit_windows_candidate.py`，复用现有私有 DACL、原生 MSVC
主机校验、Cargo 槽位与 Windows Job 回收；固定源码、宿主边界补丁、锁文件、LICENSE
及 NOTICE，并输出带禁用能力标记的 PE 候选回执。8 项单测仅编写，未执行。
本轮仅允许静态解析、摘要和补丁适用性检查；未运行 Cargo、测试、打包或实机验收。

仍为 `已阻塞`。首个生产断点仍是缺少受审 Windows 制品。已实现的替代路径为从固定
Apache-2.0 源码加现有宿主边界补丁生成双架构候选，避免使用未打补丁的官方原版。
当前 macOS 会话及禁止构建的执行范围无法生成/审查原生 PE。即使候选构建通过，
还需任务 53 在冻结共享文件接入 sigit 私有启动环境、受逐次授权约束的 Windows MCP
投影/只读索引与技能宿主读取，当前无等效完整执行路径，不能启用生产合约。
所需外部输入为两个原生标准用户构建/回归环境、候选 PE 和依赖回执，以及共享接线完成。
详见持久回执中的候选命令；保留本卡和所有安全门禁。
