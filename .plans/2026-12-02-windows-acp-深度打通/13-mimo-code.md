# 任务 13 · MiMo Code · `mimo-code` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `mimo-code` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.1.17。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/mimo-code.json`。
- 新建本适配器的探针 `scripts/acp_windows/mimo_code.py` 与脱敏回执 `docs/dev/acp/windows/mimo-code.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/mimo_code.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/mimo_code.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_mimo_code.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/mimo-code/`。

## 上下文

当前注册命令 `npx`，默认参数 `&["-y", "@mimo-ai/cli@0.1.17", "acp"]`。受管 Bash/沙箱与 Node 入口存在 Windows 差异，现有挂载由模型同端口桥接。

- 仓库对照 [ mimo-code.md ](../../docs/dev/acp/mcp-acceptance/mimo-code.md)。
- 仓库对照 [ mimo-code.md ](../../docs/dev/acp/skill-coexistence/mimo-code.md)。
- 仓库对照 [ mimo_code.py ](../../scripts/acp_skill_coexistence/mimo_code.py)。

## 测试计划

- 在 `scripts/acp_windows/mimo_code.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent mimo-code --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_mimo_code_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 复用固定 --pure 启动及本地桥，分别验证 build/compose 与 plan 实际工具目录，触发只读工具、目标 MCP 及拒绝，无默认授权上调；检查取消后桥回收。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 快速执行记录

- `4fbeff3c7e` 已提交双架构固定安装、网关诊断探针及门禁测试。两份原版 ZIP 的摘要和 PE 身份已核对。
- 首个实施断点是原版启动依赖进程内 SDK 的 TCP 监听，且原生工具默认允许。已核对固定源码、Darwin 受审补丁和离线 Windows LPAC 入口。受管模式仍需要固定的 Windows 补丁产物与请求级私有 IPC，CLI-local 仍需要共享显式授权门控。
- 静态依据、任务 53 的共享修复与双架构复跑命令见 [持久回执](../../docs/dev/acp/windows/mimo-code.md)。未运行 Cargo、测试、打包或原生验收，保留本卡跟踪实施阻塞。
- 续查确认 `f1695da496` 已接入桌面完全访问授权门控并修正能力元数据。网关无桌面上下文及客户端无桌面工作区的路径仍缺同等授权约束。Linux 审批候选仅构建 GNU Linux 制品，Windows 两架构仍缺补丁 PE 和受控 IPC。维持两种模型来源关闭。
- `1e5bd78893` 已补齐两种来源选择的生产网关拒绝断言、跨平台元数据断言和探针单元测试。只做了静态核对，所有运行验证待统一执行。
- 本轮按 `do-task-plans-speed` 实施 Windows 独立候选构建：固定原源码、锁及两份补丁 SHA-256，固定 Bun 1.3.14 双架构 npm SRI，复用原生架构/PE/私有 DACL 入口，只产出私有候选及身份回执，不改生产安装合约或模型来源门禁。Windows 审批补丁沿用 Linux 候选的调用 ID 绑定、仅单次审批、拒绝会话直连 MCP，限定 `win32` 与受管启动引用。补 7 个单元测试方法，全部未执行。
- 首个剩余实施断点仍是共享 AppContainer 缺请求级配置、限定读取和模型/MCP 私有 IPC，且无桌面上下文的可信原生授权未齐。替代路径已落实到独立候选构建；不能通过回环 TCP、原版默认允许工具或生产开启模型来源替代隔离。Windows 候选补丁没有改变原版默认工具权限。
- 所需前置交付：任务 53 负责的共享入口提供可信授权及可撤销私有 IPC，之后本 key 绑定候选 PE 和配置再推进生产接线。Windows 标准用户原生双架构环境与候选产物仍待统一构建/验收。本轮未执行 Cargo、单元测试、打包或实机验收；保留 `已阻塞` 与编号卡，详细输入来源及复跑命令见持久回执。
- 扩大范围续接：任务 53 已交付独立会话句柄，任务 15 的 `cc5ec9ec0d` 已落地普通 actor 支持。本卡新增 MiMo 独立协议、actor 租约、网关 backend 绑定与固定源码 FFI 桥。模型配置及 SSE 经继承句柄传输，无监听器/真实令牌；生命周期回收与现有模型校验串接。原生入口增加当前宿主工作区及显式完全访问检查，网关分别消费桌面或已核验的非桌面上下文，无上下文默认拒绝。新增独立单元测试，均未执行。
- 当前明确实施缺口缩小为本 key 的受管文件读取/技能/MCP broker：现行模型专用 runner 拒绝这些子进程请求，不将共享句柄当作工具授权。候选 v2 的构建入口已接第三份补丁和桥源码摘要，但双架构 PE 未制备，生产合约继续双来源关闭。未运行 Cargo、单元测试、打包或实机；保留 `已阻塞`，不宣称完整逐工具接线完成。详见持久回执的生产接线续接段。
- 消费任务 53 的 `0ec1e5de4`，候选 v3 已实现实际工具目录和 `_shiju/mimo/tool` 消费者：固定源码复用原 MCP 工具的单次 `ctx.ask` 与结果归一化，但仅执行私有句柄回调；完整参数、原 callId 和当前 ACP session/prompt/启动引用进入同一 RPC 序列。宿主逐项核对活动请求身份，定义/schema 与审批目录一致后只对选中工具设 `ask`；原生默认拒绝、重复 ID 不重试、撤权不回传、无直连回退。
- 制备入口已固定新增 mjs 输入摘要及 v3 回执，新增 6 个 Node 独立测试并补 Rust/Python 独立用例，均未执行。核查现有 Windows 网关尚无同时满足原受审 worker/目录/可撤销策略约束的 MiMo MCP 执行器，非空挂载继续拒绝；未制备双架构 PE，不开放生产来源或未受审路径。文件读取/技能及受审原生执行器仍缺，保留 `已阻塞` 与卡片；未运行构建、测试或其他运行验证。
