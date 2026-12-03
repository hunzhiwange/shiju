# 任务 15 · Stakpak · `stakpak` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `stakpak` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 0.3.88。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/stakpak.json`。
- 新建本适配器的探针 `scripts/acp_windows/stakpak.py` 与脱敏回执 `docs/dev/acp/windows/stakpak.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/stakpak.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/stakpak.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/stakpak.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_stakpak.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/stakpak/`。

## 上下文

当前注册命令 `stakpak`，默认参数 `&["acp"]`。当前受管包偏 Darwin，原版会话声明可能被忽略，受审桥需 Windows 进程重启语义。

- 仓库对照 [ stakpak.md ](../../docs/dev/acp/mcp-acceptance/stakpak.md)。
- 仓库对照 [ stakpak.md ](../../docs/dev/acp/skill-coexistence/stakpak.md)。
- 仓库对照 [ stakpak.py ](../../scripts/acp_skill_coexistence/stakpak.py)。

## 测试计划

- 在 `scripts/acp_windows/stakpak.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent stakpak --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_stakpak_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 用固定目标制品验证 TOML 路径、会话 cwd 和 HTTP 桥，挂载同时保留 view/create/str_replace；按实际批准测试临时文件写入，拒绝轮保持原哈希并验证标题/工具事件无串用。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。

本轮接入 x64 官方原包的受管安装，补了网关探针和门禁用例，提交 `77ba7d7cda`。ARM64 的首个断点是固定发行缺原生制品。x64 的首个启动断点是原版忽略会话 MCP 声明，现有受审桥依赖 Darwin Seatbelt 和匿名管道选择器。两种架构的模型来源均关闭。后续需要固定 ARM64 制品及任务 53 的隔离启动、受控 IPC 和技能挂载接线。静态依据、最小修复及回归命令见 [Stakpak Windows 回执](../../docs/dev/acp/windows/stakpak.md)。本轮未运行 Cargo、单元测试、打包或实机验收。

复核后补入 x64 原版版本、进程架构及网关握手对照，并为冷装探针加有界等待，提交 `26524acd5c`。共享离线 LPAC 尚未提供 Stakpak 所需的模型与 MCP 转发，当前工作区也无可消费的 Windows ARM64 制品。仍为实施阻塞，运行验证待统一回归。


### 本轮快速实施接续

使用 `do-task-plans-speed`；本轮不运行 Cargo、单元测试、打包或实机验收。复查确认共享 LPAC 尚未接通 Stakpak 的受控模型/MCP 转发与技能投影，合约仍是 x64 原包、ARM64 pending。

已实现独立 Windows 管道 reader 和受审桥叠加补丁，解决 selector 无法等待匿名管道及首字节后整帧无期限读取的问题；补齐 7 个单元用例和输入/输出/辅助文件摘要清单。没有修改既有 Darwin/Linux 桥身份，没有启用能力或扩大隔离网络权限。先复用 Linux 的精确审批桥补丁，再叠加 Windows 管道补丁，作为任务 53 装配受控制品的输入。

仍为 `已阻塞`：首个生产断点为 Windows 受审启动链未装配上述管道桥、模型/MCP 受控转发及技能投影；ARM64 另缺固定原生制品。已尝试的替代为保留原版 x64 安装/握手对照并先实现可独立复用的管道层，不以通用 Job 或放开 LPAC 网络替代受控启动。所需输入为任务 53 的完整启动/转发契约与受审制品装配入口，以及 ARM64 固定 PE/ZIP 和摘要。详细变更与追加回归命令见持久回执。运行验证留待统一回归。

### 模型通路切片交付（扩到前置任务 15/53）

新增 `acp_host_io::stakpak_windows::run/dispatch` 和 `StakpakStdioRelay`，复用原 LPAC、私有管道、scratch 与 Job；传输层使用正式中继 handler，绑定模型、凭据和令牌均由宿主持有。新增固定 Apache-2.0 上游源码清单、原生流式模型扩展补丁、无 Cargo 源码制备入口及 12 个测试；实际候选已制备，尚未构建。入口、协议、清单与补验命令见 [Windows 通路说明](../../patches/acp-model-source/stakpak/WINDOWS.md) 及 [持久回执](../../docs/dev/acp/windows/stakpak.md)。

剩余实施收敛为 LPAC 安全初始化、宿主选模目录、工具/MCP/技能投影，以及双架构构建身份与正式安装/启动绑定。原初始化创建 HTTP MCP/代理 listener，不能把新 stdio 传输误当成完整启动器。生产合约与能力保持关闭；总体已阻塞，传输切片独立待回归。未运行 Cargo、单元测试或实机验收，实际测试数 0。


### 普通 ACP actor 与模型管道接续

复用 `cc5ec9ec0` 的独立模型管道，已将正式请求的 profile/RelayContext 接到普通 ACP actor；新增请求租约、真实 PID 回报、关闭/失败时的撤权及 join 回收，未绑定时禁止普通 Job 回退。生产制品合约在绑定与 LPAC 创建前重复校验，当前 x64 原包及 ARM64 pending 继续拒绝；无新增网络权限或匿名回环。复用已有 `prepare_windows.py` 的固定源码与双架构目标，不重复制备流程。

新增 7 个 actor/租约用例和 3 个 profile 绑定用例，未执行。本轮只做源码语法/差异检查，不运行 Cargo、单元测试、打包或实机。总体仍为 `已阻塞`：最小传输可供正式调度消费，但固定候选尚缺 LPAC 安全初始化、宿主选模目录与工具/MCP/技能投影，且两架构受审 PE/ZIP 尚未生成及登记。所需下一步是补齐原生初始化和工具投影后，以现有固定 MSVC 源码路径构建、登记产物摘要，再执行统一回归；不能单靠改开合约兑现支持。详细接线、未验证项和回归命令已写入持久回执。


### LPAC 原生初始化接续

已用实际固定源新增 `windows-initialization.patch/json`，提供无需供应商配置、凭据、模型缓存和自动网络服务的私有 ACP 实现及独立 `stakpak-windows-chat` 入口；原受管 Windows 主入口在配置加载前转入同实现，普通和其他平台不改。宿主继承管道 `describe` 只下发当前请求模型，撤权后拒绝；同会话同模型可幂等确认，改选、工具/MCP/技能/恢复均拒绝。`prepare_windows.py` 已接入本层并实际从固定归档完成输出摘要核对，不运行 Cargo 或产物。

新增 6 个原生初始化/流式/拒绝/取消用例、2 个宿主描述/撤权用例和 3 个 Python 制备校验用例，均未运行；原有 API 流用例增加描述基线。最小模型入口源码已齐，深度任务仍保留：正式双架构制品、原生验证以及独立工具/MCP/技能实现尚缺，不开启模型来源合约。已不再把离线初始化列为外部阻塞；下一步以固定源在两架构原生工具链构建并核验摘要与回执。详见持久回执与 WINDOWS.md。
