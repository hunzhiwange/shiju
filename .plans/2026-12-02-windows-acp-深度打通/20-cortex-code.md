# 任务 20 · Cortex Code · `cortex-code` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8
- 状态 `已阻塞`
- 当前首断点：安装已接入完整双架构清单及固定 Playwright 链接的本地物化；Cortex Windows 模型/MCP 与工作区隔离接线仍未实现，两种模型来源保持关闭。
- 目的 完成 `cortex-code` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.2.46+175654.6f8561fd271f。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/cortex-code.json`。
- 新建本适配器的探针 `scripts/acp_windows/cortex_code.py` 与脱敏回执 `docs/dev/acp/windows/cortex-code.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/cortex.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/cortex_code.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_cortex_code.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/cortex-code/`。

## 上下文

当前注册命令 `cortex`，默认参数 `&["acp", "serve"]`。受审产物为 Darwin 组合，原生 session/new 可能忽略会话 MCP，需要 clientTools 扩展接线。

- 仓库对照 [ cortex-code.md ](../../docs/dev/acp/mcp-acceptance/cortex-code.md)。
- 仓库对照 [ cortex-code.md ](../../docs/dev/acp/skill-coexistence/cortex-code.md)。
- 仓库对照 [ cortex_code.py ](../../scripts/acp_skill_coexistence/cortex_code.py)。

## 测试计划

- 在 `scripts/acp_windows/cortex_code.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent cortex-code --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_cortex_code_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 校验 Windows 正版发行与版本对应的配套文件。验证 clientTools 注册、匹配当前 cwd/会话、官方读与已登记 MCP 并存及撤权回执；没有等效官方能力时保存发行与协议断点。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 扩大授权后的安装实施（2026-12-03）

已重新下载并只读盘点官方两架构原包，完整链接表每包仅两个 Playwright CLI symlink，目标均为包内已固定普通 `playwright-core/cli.js`。原脚本依赖相对模块路径，不能直接复制；在用户明确授权的本地安装范围内新增精确转换：核对原始链接类型/目标、普通源身份和摘要，在现有 DACL 暂存内独占生成已哈希 CommonJS 转发文件，不重打包、不发布、不忽略任何成员。

已修改共享 TAR 提取与 Rust 合约/发现入口，支持精确固定 GNU 长名和供应商空目录，保留边界、别名、链接替换/逃逸/循环/缺目标、篡改、未声明条目及重解析点拒绝；不修改 Gemini 和 Poolside 合约。Cortex 合约改为安装 `reviewed`，x64 固定 14129 个普通输出文件及两个空目录，ARM64 固定 7802 个普通输出文件及一个空目录。完整依赖与许可证全部保留，两种模型来源均为 false。

已补独立 Rust 安装身份测试、Python TAR 转换及相对 require/替换/长名测试，并更新本 key 探针为真实网关冷装、全树身份、发现与幂等流程。按 `do-task-plans-speed` 未运行 Cargo、单元测试、打包、安装或实机，验证留待统一回归。此前“必须等待无链接官方发行”的结论由本轮实施取代。

任务仍为 `已阻塞` 并保留编号卡，因为完整目标还缺固定 PE 的 Windows 工作区、模型和 clientTools/MCP 隔离接线；原 Darwin 组合不能直接使用，离线 LPAC 不能承载当前 HTTP 模型中继。下一步实现会话/模型绑定与逐次工具审批、撤权和 Job 回收，再补技能、恢复及原生双架构证据；仅完成安装不代表全能力完成。持久回执已改为当前实现，包含固定制品、完整链接/空目录表和统一回归命令。早期实施记录如下，历史安装断点不再表示当前状态。

## 早期快速实施回执（已被上述安装实施取代）

已下载并静态核对官方同版 Windows x64 和 ARM64 归档以及主入口 PE。首个生产断点是共享 Windows 安装器只接受 ZIP、版本目录拒绝 `+`，而供应商发放带顶层目录的 TAR.GZ。Cortex 的受审模型与 MCP 启动链仍依赖 Darwin 沙箱。共享最小修复、双架构候选身份、协议静态证据和复跑命令均记录在 [持久回执](../../docs/dev/acp/windows/cortex-code.md)，交任务 53 继续接线。

候选合约保持 `pending`。已编写网关负向探针、Windows 驱动门禁及相关单元用例。按本轮快速范围，未运行 Cargo、单元测试、打包或原生验收。

复核共享提交 `f1695da496`。公共 stdio 夹具与 Windows 验收版本/平台回读已接线。Cortex 已补归档内版本和入口身份检查、网关发现与模型来源拒绝断言。共享安装仍缺固定 TAR.GZ 和双架构配套树入口，LPAC 仍缺 Cortex 的工作区与模型/MCP 代理，保留已阻塞。此次未运行验证。

## 2026-12-03 接续快速实施

使用 `do-task-plans-speed`，复查当前工作区后新增候选入口的流式 PE32+ / EXE / 当前原生架构校验与成功回执 Machine，补写三个单元测试方法及归档正负对照。未运行 Cargo、单元测试、打包或实机验收，运行验证留待统一回归。详情和原有复跑命令见持久回执。

状态仍为 `已阻塞`。首个断点：共享 `windows.rs` 仅支持 ZIP/裸 PE 且版本路径拒绝 `+`，`install.py` 非 PE 分支只接受 ZIP，无法安装固定供应商 TAR.GZ。后续还有配套树清单和 Windows 工作区/模型/MCP 隔离中继缺口。已排查裸 PE（丢配套树）、Darwin 补丁（Mach-O/Seatbelt）和离线 LPAC（缺 HTTP 模型与工具代理）替代路径，均不能安全承载目标能力。冻结共享文件由任务 53 负责；需要其安装支持与受控中继后才能继续接通本 key，原生验证另需双架构授权环境及账号。保留双架构 `pending` 和 Windows 模型前置拒绝，不删除任务卡。

## 共享 TAR.GZ 修复后的制品复查

共享提交 `6b6773d57` 已解除上述 TAR.GZ、版本 `+` 和文件内部空格缺口。当前首个断点是供应商两种原包均含 Playwright 链接，共享提取器按安全合约拒绝。按 `do-task-plans-speed` 只读获取官方固定清单及现行安装脚本，未运行验证。

同版官方清单 `packages.windows` 仍仅列现有 amd64 / arm64 两包，摘要未变；`core_packages` 仅 Linux，`sandbox_packages` 仅 Darwin。官方脚本只消费 `packages`，对链接提取失败警告后继续；这不是无链接替代发行。脚本的 MSI/Inno 布局注释没有同版制品地址、摘要或依赖清单，检索到的 Desktop 安装材料不能替代固定 CLI 版本。仓库现有 Cortex 制备流程限定 Darwin ARM64，没有可采用的完整授权 Windows 等价流程。来源与排查细节见持久回执新增章节。

保留 `已阻塞`、双架构 `pending` 及模型来源拒绝；本轮不重打包、不发布、不忽略链接、不运行 Cargo/单元测试/打包/实机验收。需要供应商输入：同版双架构无链接官方归档、固定 URL 与 SHA-256、完整依赖资源清单、签名许可及 ARM64 支持说明；等价制品则需要明确授权及完整可复现的受审制备流程与输出身份。取得可用制品后补本 key 安装清单和测试，后续仍需受控工作区及模型/MCP 中继。实施条件未齐，不删除编号卡。
