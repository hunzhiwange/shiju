# 任务 38 · Cursor · `cursor` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 目的 完成 `cursor` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 2026.11.11-b912975。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/cursor.json`。
- 新建本适配器的探针 `scripts/acp_windows/cursor.py` 与脱敏回执 `docs/dev/acp/windows/cursor.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/cursor.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/cursor.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/cursor/`。

## 上下文

当前注册命令 `cursor-agent`，默认参数 `&["acp"]`。Windows 已有官方 PowerShell 安装入口，Darwin v5 补丁锁定大量特定文件。

- 仓库对照 [ cursor.md ](../../docs/dev/acp/mcp-acceptance/cursor.md)。
- 仓库对照 [ cursor.md ](../../docs/dev/acp/skill-coexistence/cursor.md)。
- 仓库对照 [ cursor.py ](../../scripts/acp_skill_coexistence/cursor.py)。

## 测试计划

- 在 `scripts/acp_windows/cursor.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent cursor --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_cursor_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 核对同版本 Windows 官方包及可审改动，不继承 Darwin 文件哈希。验供应商登录及受管私有 Chat 入口，按 shell/MCP 的实际目录和分派证明共存，测试冲突、取消、有界续轮和管理员权限。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速执行回执

已固定两架构官方原版 ZIP，编写制品与网关拒绝探针及独立单元测试。首个实施断点为冻结的 Windows 合约只能返回 `.exe` 和固定参数，无法将随包 `index.js` 绑定到受审运行目录。受管模式还缺 Windows 补丁锚点及私有配置/历史接线。任务 53 的静态依据、最小修改和原生复验范围见 [持久回执](../../docs/dev/acp/windows/cursor.md)。

复核共享 ZIP、单文件 PE 安装及桌面诊断。已补齐双架构 352/380 个文件摘要和可选的原版版本、ACP 握手对照。单文件 PE 入口无法承载 Cursor 随包脚本和模块树，生产 ZIP 仍缺受审脚本绝对路径绑定和 npm scope 路径支持。受管 Windows 补丁及私有状态校验仍待接线。

本轮未运行 Cargo、单元测试、打包和实机验收。

## 2026-12-03 接续

使用 `do-task-plans-speed` 复查当前共享工作区后，生产首断点仍为 `cursor_windows_script_entry_not_bound`：共享 `NativeArtifact` 没有脚本路径绑定，`relative_file` 仍拒绝 npm scope 的 `@`。按公共归属不修改冻结共享文件；相对脚本、供应商 `.cmd` 和单文件 PE 的替代路径均不能满足完整性、项目工作目录或执行策略要求。需任务 53 提供受审脚本绝对路径绑定及合法 npm scope 路径支持；之后仍需本 key 的 Windows 补丁锚点、私有配置/历史与技能接线，不能删除卡或升为待回归。

本轮实际加固独占原版解包探针，先核验全体文件再落盘，拒绝非空/相对/重解析或重定向目标，并校验目录条目；编写四个单元测试方法。实现与依据见持久回执。按调度约定未运行 Cargo、单元测试、打包或实机验收，实际新增测试执行数为 0；保留 `已阻塞`。无需新增供应商资料即可推进共享接线，原生回归仍需获授权的 Windows x64、ARM64 标准用户环境和网关制品。

## 任务 53 脚本绑定后的接续

已消费共享提交 `16d86e170`，将两架构官方 ZIP、原版全部 352/380 项文件摘要与受审 Node/绝对脚本入口接入生产 `reviewed` 安装和发现合约。原有制品不改包、不调用供应商执行策略绕过包装器。补齐 x64 Bash 扩展的原生架构清单；两架构实际所需 PE 各 9 项，ARM64 的 Bash 扩展从优先的 `build/Release` 加载，保留包内其他平台文件摘要。

编写真实网关安装探针，覆盖冷装、默认脚本身份、完整树及所需 PE 架构、幂等、Node/脚本/扩展篡改拒绝并恢复、生产入口版本/握手及清理回执；补独立安装器与探针单元测试。两种模型来源继续关闭，私有历史、技能和审批门槛不变。旧脚本绑定断点解除；新首断点为 `cursor_windows_vendor_login_and_managed_model_unverified`。供应商登录缺原生证据，受管补丁仍没有 Windows 锚点与等效配置/历史校验，不能用 Darwin 补丁或放开全局状态代替。额外发现共享加载器过滤未覆盖 tree-sitter 原生模块重定向环境，需任务 53 在开放模型来源前接线或提供同等安全证明，细节见持久回执。

状态仍为 `已阻塞`，保留编号卡。所需后续输入：固定 Windows 双架构受管源码锚点/产出摘要、共享加载器环境保护，以及获授权的原生标准用户网关与供应商登录环境。没有新增外部服务访问、发布或打包。本轮仅静态读取 ZIP/源码、AST 与差异检查；Cargo、单元测试和实机验收均未运行，测试有效执行数为 0，运行验证留待统一回归。
