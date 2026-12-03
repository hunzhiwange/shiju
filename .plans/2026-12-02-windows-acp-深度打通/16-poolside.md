# 任务 16 · Poolside · `poolside` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `poolside` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 1.0.16。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/poolside.json`。
- 新建本适配器的探针 `scripts/acp_windows/poolside.py` 与脱敏回执 `docs/dev/acp/windows/poolside.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/poolside.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/poolside.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_poolside.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/poolside/`。

## 上下文

当前注册命令 `pool`，默认参数 `&["acp"]`。挂载依赖 Docker 私有设置和暂存写回，Docker 与原生 Windows 上层回执需分别保存。

- 仓库对照 [ poolside.md ](../../docs/dev/acp/mcp-acceptance/poolside.md)。
- 仓库对照 [ poolside.md ](../../docs/dev/acp/skill-coexistence/poolside.md)。
- 仓库对照 [ poolside.py ](../../scripts/acp_skill_coexistence/poolside.py)。

## 测试计划

- 在 `scripts/acp_windows/poolside.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent poolside --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_poolside_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 在已授权的 Windows Docker 环境验证工程目录映射、私有设置切换、取消与只读约束、暂存写批准/拒绝。验收挂载读与 MCP 同轮，拒绝旁路写回，检查缺 Docker 或架构产物缺失的明确失败。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

## 实施回执

- 提交 `35c96476aa` 固定两个原版 tar.gz 与 PE 摘要，补齐生产网关拒绝探针、模型驱动门禁和定向测试。
- 首个代码阻塞点是受管安装器只接收 ZIP。私有启动目录在 Windows 仅允许 GLM，Poolside 现有受审启动器依赖 Unix Docker socket 和 Seatbelt。任务 53 的最小共享修复、供应商同意边界和双架构复验条件见 [持久回执](../../docs/dev/acp/windows/poolside.md)。
- 已静态核对两个归档、唯一可执行文件及 PE 架构。Cargo、单元测试、打包、Docker 和 Windows 原生验收均未运行。
- 续查共享提交 `f1695da496`，Windows 能力回读已省略 Darwin 历史元数据，stdio 和 HTTP 验收夹具可供后续复验。`f90a2a1256` 新增原版诊断对照、能力回读断言和单元测试。共享安装仍只支持 ZIP，Poolside 私有 DACL 与 Docker 隔离入口仍缺，本卡继续标记 `已阻塞`。本轮只检查脚本语法与 Git 差异，未运行验证。

- 2026-12-03 快速实施：共享 `ArchiveFormat` 已支持 ZIP/原始 PE，仍无 tar.gz；生产合约维持 `pending`。已加固本 key 原版候选探针的有界解包、稀疏/多成员拒绝、摘要及架构失败清理、已有目标保留和损坏归档分类，并补独立单元测试。未修改共享冻结文件，未运行 Cargo、单元测试、打包或实机验收。
- 本轮仍为 `已阻塞`：首个断点是任务 53 的 tar.gz 安装/经 EULA 同意的导入；后续缺 Windows Docker 与宿主隔离入口。已评估原始 PE 合约及直接替换 Docker 端点，两者分别无法消费供应商归档、无法提供等效宿主隔离；保留显式原版诊断替代。所需输入及统一回归命令见持久回执。


### 当前阻塞（共享 TAR.GZ 修复后）

- 共享 `6b6773d57` 已消除 TAR.GZ 格式阻塞。重新下载固定官方双架构归档并静态复核原始成员名、压缩摘要、入口摘要和 PE 架构：x64 解压流为 50,749,440 字节、EXE 为 50,742,672 字节；ARM64 解压流为 46,848,000 字节、EXE 为 46,838,160 字节。无顶层目录或扩展头，原始入口名与候选一致。
- 候选字段已对齐共享固定 TAR.GZ 合约，包含精确压缩/解压大小和全文件清单；独立探针及单测同步补精确大小断言，深度失败分类更新为 `poolside_explicit_eula_consent_unavailable`。两架构生产合约继续 `pending`，两种模型来源关闭。
- 当前首个真实阻塞为显式 EULA 同意接线：网关安装请求仅支持 `report` 和 `install_id`，未找到可复用的供应商条款确认/同意记录或受审导入入口。供应商脚本有交互确认及 `POOL_INSTALL_ACCEPT_EULA=1`，本轮只读取，未运行、未设置此变量，不将普通安装点击或继承环境当作用户同意。
- 后续仍需 Windows 私有启动目录与 Docker/宿主隔离实现及双架构原生环境。所需共享输入是供应商条款显式同意通路或经用户主动首方安装后的受审导入通路。本轮未运行安装、Cargo、单元测试、打包、实机验收或发布；保留 `已阻塞`，验证留待统一回归。历史记录中的格式阻塞以本节为准。


### 当前实施（显式 EULA 接线后，以此为准）

- 已实现注册层按当前请求的 `accepted` 与代理/版本/架构/摘要/条款 URL 全量匹配，覆盖旧无同意安装函数，校验先于发现、下载和暂存。没有全局或环境同意状态，不能复用并行请求的选择。
- 网关 GET 公开固定制品和条款；POST 接收显式同意，客户端保留认证与租户上下文；新增正常 CLI `desktop acp-install-instructions` 与 `desktop acp-install --consent`，既有 `--yes` 只确认宿主变更。未触碰桌面在途修改或 Gemini 负责的共享安装文件。
- 双架构 TAR.GZ 合约改为只开放安装的 `reviewed`，固定参数 `acp --sandbox required`，两种模型来源仍关闭。已补注册层、HTTP、客户端、CLI 独立单元测试并更新本 key 探针与模型门禁测试。
- EULA 产品入口阻塞已解决；本轮没有代用户接受、运行安装、Cargo、单元测试、打包、实机或发布。当前首个实施阻塞为 Windows Docker 与宿主隔离/私有状态及生命周期，保留 `已阻塞`；验证留待统一回归，命令和安全边界见持久回执。
