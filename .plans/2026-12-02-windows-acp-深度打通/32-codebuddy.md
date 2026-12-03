# 任务 32 · CodeBuddy · `codebuddy` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `codebuddy` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 2.179.3。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 当前阻塞

提交 `9ba8575aa9` 固定双架构 npm 候选，加入生产网关拒绝探针、技能环境冲突修复及单元测试。首个静态断点是生产安装器只接收独立 EXE，无法表示固定 Node 入口。ARM64 还需要等效搜索和受限执行制品或证据。共享最小接线、Shell 补丁边界及复跑命令见 [持久回执](../../docs/dev/acp/windows/codebuddy.md)，由任务 53 接续。Cargo、单元测试、打包和实机均未运行。

复查共享提交 `f1695da496`、`cdbd137ec0`，ZIP 与单文件 PE 仍无法表示此 Node/npm 入口，GLM 兼容分支也不适用。提交 `439b38672b` 补齐本地固定归档的原版版本与握手探针、网关拒绝细节及单元测试。生产入口、传递依赖锁定和 ARM64 等效能力仍缺，维持阻塞。未运行验证。

## 本轮接续（快速执行）

- 复查当前共享 `windows.rs`：`Target` 仍仅有 Pending、AuthenticatedHost、GlmCompat、Reviewed；Reviewed 的 `ArchiveFormat` 只有 Zip/Pe，且要求 `.exe` 入口。CodeBuddy 的固定 `node.exe <JS launcher> --acp` 无可用的非 GLM 生产分支；不将 npm 候选伪装为独立 PE，也不修改任务 53 归属的共享分派器。
- 已修复本 key 补丁器的 Windows 默认编码与 CRLF 输出问题：包元数据和 manifest 固定 UTF-8 解码，补丁输出采用 UTF-8 字节写入，保持全部 bundle 的校验先于写入。同步双架构候选的 apply.py 摘要；补写独立测试，覆盖中文/LF、后续 bundle 校验失败时无部分写入及包身份拒绝。
- 仍缺：共享受审 Node/npm 安装与精确启动验证、完整传递依赖锁定、Windows Shell 原生补丁输入及 ARM64 等效搜索/受限执行证据。可行替代 ZIP/PE 与 GLM 分支已按当前源码复查，不能表达此入口。原版私有诊断仅能提供握手对照，不能替代生产安装与权限证明。
- 所需后续输入：任务 53 提供支持固定 Node、JS launcher、私有依赖树及精确 argv 的生产合约分支；供应商或受审来源补齐 ARM64 等效能力制品/证据。之后在本 key 文件接入并用两架构原生环境回归。
- 按 `$do-task-plans-speed`，本轮未运行 Cargo、单元测试、打包或实机；新增测试有效执行数为 0。统一回归追加 `py -3 -m unittest discover -s scripts/tests -p test_codebuddy_patch.py`，原回归命令保持。真实实施阻塞未解除，保留本卡 `已阻塞`。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/codebuddy.json`。
- 新建本适配器的探针 `scripts/acp_windows/codebuddy.py` 与脱敏回执 `docs/dev/acp/windows/codebuddy.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/codebuddy.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/codebuddy.rs`。
- 核查或定向修改 `crates/libs/acp-client/src/client/codebuddy_access.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/codebuddy.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/codebuddy/`。

## 上下文

当前注册命令 `codebuddy`，默认参数 `&["--acp"]`。Windows 核心断点是固定受管入口、--acp 参数及 ToolSearch/DeferExecuteTool 分派。

- 仓库对照 [ codebuddy.md ](../../docs/dev/acp/mcp-acceptance/codebuddy.md)。
- 仓库对照 [ codebuddy.md ](../../docs/dev/acp/skill-coexistence/codebuddy.md)。
- 仓库对照 [ codebuddy.py ](../../scripts/acp_skill_coexistence/codebuddy.py)。

## 测试计划

- 在 `scripts/acp_windows/codebuddy.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent codebuddy --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_codebuddy_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 验证 npm 实际 Node 入口带 --acp、私有模型和技能隔离，保留延迟发现并确认 Shell 回调与工作区中文路径。测完整服务名和来源、同 ID 续轮、显式拒绝和退出。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
