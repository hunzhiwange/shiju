# 任务 18 · Harn · `harn` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `harn` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.10.201。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/harn.json`。
- 新建本适配器的探针 `scripts/acp_windows/harn.py` 与脱敏回执 `docs/dev/acp/windows/harn.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/harn.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/harn.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/harn.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_harn.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/harn/`。

## 上下文

当前注册命令 `harn`，默认参数 `&["serve", "acp", "--session-environment", "isolated"]`。固定产物、私有 pipeline 与受限延迟技能注册是目前 macOS 路径。

- 仓库对照 [ harn.md ](../../docs/dev/acp/mcp-acceptance/harn.md)。
- 仓库对照 [ harn.md ](../../docs/dev/acp/skill-coexistence/harn.md)。
- 仓库对照 [ harn.py ](../../scripts/acp_skill_coexistence/harn.py)。

## 测试计划

- 在 `scripts/acp_windows/harn.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent harn --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_harn_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 从 Windows 官方/可重建受审入口验证 session-environment、工作目录和技能延迟加载。检查只读/修改权限上限；无挂载、挂载、撤除、拒绝期望 MCP 0/1/0/0，以实际返回和取消收尾计数。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 本轮执行记录

- 提交 `c6855f6b20` 固定 x64 官方候选 ZIP，补齐双架构网关拒绝探针和测试。两架构首个生产断点都是待审制品合约。x64 缺受审启动器和隔离接线，ARM64 同时缺原生制品。
- [持久回执](../../docs/dev/acp/windows/harn.md) 记录制品摘要、共享接线最小修复和复验命令。待取得双架构受审制品与等效隔离后复验。未运行 Cargo、单元测试、打包或实机探针。
- 续查提交 `4d6a8d643b` 增加 ZIP 内引擎校验及 Windows 技能门禁用例。共享 ZIP 安装器可复用，但 LPAC 宿主代理、Harn 私有运行接线和双架构受审制品仍缺。本轮仍未运行 Cargo、单元测试、打包或实机验收。
- 本轮按 `do-task-plans-speed` 复查当前工作区并新增 `patches/acp-model-source/harn/build_windows.py` 和固定输入 `windows-candidate.json`：由原生 Windows 标准用户环境从固定源码应用技能补丁，复用共享 Cargo 槽位/Windows Job，核对 Rust host 和 PE 架构，保留许可及候选引擎摘要。编写 `scripts/tests/test_harn_windows_candidate.py` 的 5 个测试方法，均留待统一回归；本轮不执行下载、Cargo、单元测试、打包或实机验收。
- 状态继续 `已阻塞`。已尝试可行替代为固定源码原生构建入口，当前仅写齐入口，尚无实际 Windows 构建回执。首个生产断点仍是双架构受审启动器、私有 stdio 宿主代理及工作目录/技能隔离；公共入口仍只允许 GLM 私有 launch profile，Harn 驱动在写配置前拒绝 Windows。需要任务 53 补齐公共接线，以及已授权双架构原生标准用户环境、预装 Rust 1.99.1/MSVC/SDK/Git，执行持久回执所列构建与原生验收。候选不充当生产制品，不降低 `pending` 或模型来源门禁；编号卡保留。
