# 任务 17 · Junie · `junie` Windows 适配

先阅读并遵守 [公共执行规则](plan.md)，再执行本任务。

- 批次 3 · 依赖 任务 6、7、8、9
- 状态 `已阻塞`
- 目的 完成 `junie` 在 Windows x64 与 ARM64 的原生接入和逐能力验收。
- 来源 当前内置注册和历史共存审计。固定对照版本 4100.5（26.11.2）。
- 会话范围 仅此 key 的 Windows 制品、适配驱动、独立测试、网关接线与回执。

## 快速执行记录

- `1b36dc0044` 固定双架构官方制品及模型拒绝门控。`90bba09fff` 修正前轮对 ZIP 成员名的判断。Windows `ZipInfo.filename` 会规范化反斜杠，现有共享安装器可以使用规范化名称匹配清单。双架构安装已接入，探针和测试覆盖发现、JAR 篡改拒绝和原版诊断。
- 剩余代码阻塞是 Junie 的 Windows 受管隔离和同端口模型/MCP 桥。共享 `spawn_isolated_stdio` 提供离线 LPAC 与私有标准流，仍缺 Junie 所需的受控宿主端口和文件访问通道。任务 53 接线前，两个模型来源继续拒绝。
- 本轮未运行 Cargo、单元测试、打包或实机验收。静态证据、最小修复及统一回归命令见 [Junie 持久回执](../../docs/dev/acp/windows/junie.md)。
- 2026-12-03 接续：采用 `do-task-plans-speed`。复查当前共享接口仍只有离线 LPAC 标准流，底层固定 cwd/环境且无受控目录与端口通道；Linux Unix relay 无法直接替代，普通宿主启动不能兑现安全合约。任务 53 的上述共享 API 仍是首个实施断点，非仅缺 Windows 实机。保留两个模型来源和技能门控，状态仍为 `已阻塞`。
- 本轮扩展独占探针：JAR、launcher 配置、JVM DLL 分别检查篡改后发现与安装拒绝，逐项恢复后再发现；回执分别记录摘要与拒绝/恢复布尔值。新增四个 Python 方法，各覆盖三种依赖的校验拒绝、错误接受、无关错误和网关异常恢复。仅静态审阅，不运行验证，命令沿用持久回执。

## 2026-12-03 扩大实施范围后的接续

- 已实现 Full Access 模型会话的候选生产链：现有网关请求绑定与 HTTP relay → Junie Windows 驱动生成受保护 `models/shiju.json`/`junie.json` 和私有 state → ACP 客户端核对当前工作区全权限、拒绝 MCP/技能 → 注册层复核完整原版安装及私有文件 → 固定官方 JRE 按原版 `junie.cfg` 的主类和 JVM 参数启动 → 现有 Job 负责回收，私有文件句柄持有到关闭。凭据仅在受保护文件中，不进 argv；Java、代理、供应商认证环境均不继承。
- 直接使用随包 Java 的 `-cp`/`-D` 与官方 custom model 配置，不修改、重打包或重新分发供应商 JAR。保留 `brave_mode=off` 后模型回读顺序。Java `user.home` 和临时目录显式指向私有 state，避免仅覆写 HOME 仍读真实 Windows 用户目录。
- 两个公开来源门禁仍为 false，实际 spawn 再查同一门禁，不把写完候选代码等同于已有原生回执。候选完整接线已落实，后续先复验 x64/ARM64 官方 Java 入口、私有配置和明确全权限的模型回复/取消/撤权，再决定开放。Safe 同端口模型/MCP 桥仍有真实实施缺口：现有会话管道不是官方 JVM HTTP 引擎可配置的传输，不能直接接到原版 Junie；仍拒绝 Safe、cli_local、MCP 和技能，不自动回退普通宿主权限。
- 本轮新增三组独立 Rust 测试：注册层固定 Java 主类、私有文件持有与身份拒绝；驱动正向私有模型落盘、目录回收/绑定撤销、错误 endpoint 与不覆盖；客户端当前全权限、固定命令与干净环境、真实 spawn 门禁。已有 stock 拒绝测试改为命中安装身份检查。按 `do-task-plans-speed` 未运行 Cargo、单元测试、打包或实机，测试数和退出码待统一回归。
- 状态继续 `已阻塞`，保留本卡跟踪 Safe 桥与双架构原生来源开放前的证据。外部输入为两个原生 Windows 环境及现有获授权网关制品；Safe 模式还需可受审的官方传输接入或宿主等效隔离通道，单独的同名管道不足以兑现。

## 文件

- 更新任务 7 的独占合约 `crates/libs/acp-agent-registry/src/managed_runtime/windows/junie.json`。
- 新建本适配器的探针 `scripts/acp_windows/junie.py` 与脱敏回执 `docs/dev/acp/windows/junie.md`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/model_source/drivers/junie.rs`。
- 核查或定向修改 `crates/libs/llm-runtime/src/acp/skill_mounts/junie.rs`。
- 核查或定向修改 `crates/libs/acp-agent-registry/src/managed_runtime/junie.rs`。
- 核查或定向修改 `crates/vw-acp/tests/onboarding_junie.rs`。
- 核查或定向修改受审补丁目录 `patches/acp-model-source/junie/`。

## 上下文

当前注册命令 `junie`，默认参数 `&["--acp=true"]`。macOS 基线依赖签名 app 布局与受限桥，现行不公布 cli_local。

- 仓库对照 [ junie.md ](../../docs/dev/acp/mcp-acceptance/junie.md)。
- 仓库对照 [ junie.md ](../../docs/dev/acp/skill-coexistence/junie.md)。
- 仓库对照 [ junie.py ](../../scripts/acp_skill_coexistence/junie.py)。

## 测试计划

- 在 `scripts/acp_windows/junie.py` 添加本卡场景的失败断言，从仓库根的 Windows PowerShell 运行 `py -3 scripts/verify_acp_windows.py --agent junie --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep`。当前 Windows 受管分支、原生协议或本卡列出的首个断点应产出具体失败。若历史差异在当前版本已经消失，保留同版本正反基线回执。
- 同一命令用于通过验证，在 x64 与 ARM64 原生标准用户环境各运行一次，另执行本卡专属对照。可先用回环模型证明真实 ACP/MCP/工具链；真实服务验证使用已有授权。
- 如果改 Rust 驱动，在对应独占测试文件补源自上述断点的最小用例并使用 `py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_junie_` 定向复验。若只改制品合约或补丁，以生产网关入口前后的行为和供应商原生测试作为定向验证。

## 实施步骤

1. 对照固定 macOS 制品与源码定位 Windows 两架构可受审的发行、依赖、签名或包完整性。先复验真实原版入口，确定首个差异及可落地的最小改造。
2. 核对官方 Windows launcher/JAR 布局、签名与 Java 启动身份；在 Safe 权限模式验证相同端口转接、批准、拒绝、取消及撤除。检查缺 Windows 受审包时安装与模型能力不开绿灯。
3. 补本 key 的 Windows 合约和实际驱动，复用任务 7 的生产安装、发现或专用首方入口。用真实网关核对能力广告和启动身份；验证没有能力时的准确拒绝。

## 完成证据

按公共验收轴保存本 key 双架构当前版本的合约身份与回执，并列出本卡特有的正负结果、终态、有效用例数与回收观测。若供应商制品、执行能力、架构或授权缺失，记录来源及首个断点，保留已获能力，按公共约定挂起该项。
