# Poolside 1.0.16 Windows 回执

2026-12-03 已接入显式 EULA 选择的生产安装路径，固定双架构 TAR.GZ 合约只开放安装、身份核验和发现。网关按当前请求校验用户明确选择的代理、版本、架构、归档摘要和条款 URL；旧入口、未同意和身份不符均在下载前拒绝。当前首个实施阻塞改为 Windows Docker 与宿主隔离入口，`cli_local`、`session_model` 继续关闭。未运行安装、Cargo、单元测试、打包、实机验收或发布。

## 显式同意的网关与 CLI 入口

`GET /v1/desktop/acp-install/poolside` 发布 `supported`、`commands` 和 `terms`。`terms` 包含 `agent`、固定 `version`、当前网关 `architecture`、固定 `archive_sha256` 以及 `terms_url: https://poolside.ai/eula`。安装能力不代表 Docker、模型、工具或技能通过；用户仍需自行阅读供应商条款。条款来自供应商 URL，ShiJu 不把制品版本冒充供应商条款版本。

正常 CLI 入口沿用现有远端网关认证、租户上下文和宿主变更 `--yes` 门禁：

```powershell
shiju desktop acp-install-instructions poolside
```

用户阅读条款并明确决定接受后，可自行保存 JSON 文件 `poolside-consent.json`，内容是 `{"accepted":true,"terms":<本次 GET 返回的完整 terms 对象>}`。`<...>` 是说明占位，需由用户替换为原始 JSON 对象；不要执行自动把 `accepted` 写为 true 的脚本。随后使用相同网关连接参数执行：

```powershell
shiju desktop acp-install poolside --consent poolside-consent.json --yes
```

API 请求为 `POST /v1/desktop/acp-install/poolside`，JSON body `{"consent":{"accepted":true,"terms":<完整 terms 对象>}}`；仍可用既有 `report`、`install_id` 查询参数。没有条款要求的其他 ACP 继续用 `{}`。不接受环境变量、全局记忆或其他安装请求留下的同意，`--yes` 单独出现也不会填充同意。跨版本、跨架构、跨制品或改换条款 URL 必须重新选择。网关和注册层安装函数都校验，每个请求独立；直接调用旧 `install_builtin_agent`、`install_builtin_agent_with_log` 也不能绕过。无同意、拒绝和失配返回 `Explicit acceptance of the current Poolside artifact EULA is required`，在幂等发现和下载之前停止。

桌面现有安装按钮保持原状，不自动代填许可选择；其旧客户端请求在网关被明确拒绝。固定安装参数为 `acp --sandbox required`；模型驱动及隔离门禁维持关闭。

## 制品身份

| 架构 | tar.gz SHA-256 | 归档内入口 | EXE SHA-256 | PE Machine |
| --- | --- | --- | --- | --- |
| x64 | `3e324f1a4b5855ba5363232c06461ec9d6d2ae1a341c827221e79779f8f2bc6f` | `pool-windows-amd64.exe` | `9ae5912a293958509bb17b37752db75cee96872045adc07a1b5ec5959be1b1cc` | `0x8664` |
| ARM64 | `8dc7d014ced3e9d3ced240bbc7dabaf696bf59f118bd271d9f4e8561e415d75b` | `pool-windows-arm64.exe` | `ab611bb50338e3b7bb0baa858025b6d220a97adb1e3ad3acdc5a935aae7d4368` | `0xaa64` |

两个归档的摘要与上游发布的校验表一致。静态读取各得到一个普通 PE32+ 可执行文件，两个 EXE 均有证书表，Authenticode 信任链待原生核对。上游将 Windows 标为预览。首方 PowerShell 安装器按架构选归档、检验摘要并把入口命名为 `pool.exe`，安装前要求用户接受 EULA。固定标签的公开仓库提供使用说明和授权文件，未见 Poolside 引擎构建源码。本次仅核对原版归档，Windows 补丁尚未生成。 [固定发行](https://github.com/poolsideai/pool/releases/tag/v1.0.16) · [校验表](https://github.com/poolsideai/pool/releases/download/v1.0.16/checksums.txt) · [固定版安装说明](https://github.com/poolsideai/pool/blob/v1.0.16/README.md#install) · [首方安装脚本](https://downloads.poolside.ai/pool/install.ps1) · [授权文件](https://github.com/poolsideai/pool/blob/v1.0.16/LICENSE.md)

## 共享接线与剩余阻塞

- **安装与用户同意**。共享 TAR.GZ 安装已接通本 key 的双架构 `reviewed` 合约，继续核对精确压缩/解压大小、完整文件清单、原始入口摘要与 PE 架构，并复用私有暂存及原子发布。新同意入口见上节。安装正向路径、取消、重试、幂等、重启发现、错误架构和摘要篡改仍留待统一回归；本轮只编写注册层、HTTP、客户端与 CLI 独立测试。 [网关安装接口](../../../../crates/libs/gateway-desktop/src/desktop_acp_install.rs) · [同意校验](../../../../crates/libs/acp-agent-registry/src/install_consent.rs)
- **宿主私有状态和真实隔离**。`AcpLaunchProfile::new_for_agent` 的 Windows 私有 DACL 分支目前仅接收 GLM。任务 53 可复用已有 DACL 构造处理经审查的 Poolside 启动器，并保留非受审入口的拒绝。Poolside v3 的引擎用 Unix Docker socket，启用技能后使用 Seatbelt 限制宿主扫描和激活，MCP stdio 另走受审 worker。Windows 补丁需先确认原版引擎能通过 Windows Docker 端点运行固定镜像和只读绑定，再为宿主提供等效受控通路，将引擎、MCP worker 与 Docker 容器分别纳入权限和生命周期。保留本机回环模型绑定，禁止把可控制 Docker 的端点透传给模型工具，验证重解析点拒绝、私有目录读取范围及会话结束后的回收。 [私有启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Poolside 启动器](../../../../patches/acp-model-source/poolside/launcher.py) · [MCP 桥](../../../../patches/acp-model-source/poolside/mcp_bridge.py) · [Windows 隔离标准流](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs)

共享提交 `f1695da496` 已让 Windows 能力回读省略历史版本及平台，Poolside 探针补齐这两个字段的拒绝断言。同一提交增加了 stdio 和 HTTP 验收夹具，后续可用 stdio 与 Poolside 私有 HTTP 桥对接验证。当前 AppContainer 零能力入口通过私有标准流通信，直接 Docker 端点、挂载和宿主扫描仍需受控通路。 [能力注解](../../../../crates/libs/llm-runtime/src/acp/controls.rs) · [共享验收夹具](../../../../scripts/verify_acp_windows.py) · [原生隔离回执](../mcp-acceptance/windows/native-isolation.md)

现有技能接线只将经验证的视图交给受审启动器。历史 Darwin ARM64 回执覆盖了只读技能绑定、单轮原生读与 MCP 同调用 ID 回传、单次审批，以及宿主写回前目标尚不存在。Windows 需重新证明这些行为。 [技能投影](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/poolside.rs) · [Darwin Docker 与网关回执](../skill-coexistence/poolside.md)

## 待回归

在 Windows 11 x64 与 ARM64 各用原生标准用户及对应网关运行。可将同架构原版归档的绝对路径设置为 `SHIJU_ACP_WINDOWS_POOLSIDE_ARCHIVE`，探针会检查归档、唯一 EXE、摘要和架构。生产网关探针检查安装条款发布、无同意请求及旧入口拒绝、冷装环境发现与两种模型来源关闭。原版诊断与无同意/拒绝/错误版本的门禁检查后，深度失败更新为 `poolside_windows_docker_host_isolation_unavailable`，前置断言失败会优先报告。探针不为有效制品生成同意，不执行生产安装；正向安装需用户通过上述显式入口选择。

已获授权的原版对照可同时设置 `SHIJU_ACP_WINDOWS_POOLSIDE_STOCK=1`。探针只使用私有目录中已核对的原版 PE，以 Job Object 运行 `--version` 并核对进程架构和退出回收，再通过网关诊断发送一次 `initialize`，固定启动参数为 `acp --sandbox required`。握手结果单独记录。若返回启动或握手失败，使用该诊断状态定位首次中断，Docker 映射、模型、提示和工具执行仍需后续回归。

```powershell
py -3 scripts/verify_acp_windows.py --agent poolside --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_poolside_windows_acceptance.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_poolside_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_poolside
```

原生入口接通后，单独记录上层 ACP 的版本、身份、握手、会话创建、鉴权、模型和私有状态切换、提示终态、取消、超时与恢复能力。Docker 回执记录端点和镜像身份、工程目录映射与选中技能绑定的只读属性，并验证缺 Docker 时的明确失败。挂载轮核对原生读取与 MCP 的调用 ID 及续轮结果，撤除、拒绝和取消后检查下游调用为零。写入用无害私有文件覆盖批准、拒绝、取消以及禁止直接写回，记录宿主 ACP 回调前后的实际文件状态。结束后分别检查网关进程树、MCP worker、容器和临时工作区回收。

当前已静态检查两个归档。Windows 原生启动、Docker、回环模型、真实模型及回收用例均为零，终态和进程退出码未采集。本轮未运行 Cargo、单元测试、打包或实机验收。

## 2026-12-03 早期快速实施记录（TAR.GZ 共享修复前）

复查当前共享代码后，`ArchiveFormat` 已有 `Zip` 和 `Pe`，但未增加 tar.gz；不能将供应商归档标记成原始 PE，或在未经过同意边界时自行重打包并发布生产合约。`poolside.json` 两架构继续为 `pending`，模型驱动的 Windows 拒绝保持不变。现有启动器仍通过 Unix Docker socket 和 Seatbelt 处理原生技能扫描；简单替换为 Windows 命名管道会绕开宿主隔离要求，因此本轮不启用该路径。

原版制品探针已补上解包边界：在读取下一成员或落盘之前限制唯一常规文件大小（256 MiB），拒绝稀疏文件、链接、路径改写和多成员；落盘过程中计算入口摘要，摘要或 PE 架构不符以及读取失败时清除本次创建的文件，保留已存在的目标；损坏归档使用固定失败类别。只有入口摘要和架构全部通过才记录候选身份，仍不安装、不执行候选，也不改变生产能力广告。已编写两架构正向与上述拒绝/清理用例，加入现有独立 Python 测试文件。

首个生产阻塞仍是共享任务 53 的 tar.gz 安装或经 EULA 同意的固定制品导入入口；后续还需 Poolside 私有 DACL 启动目录与等效 Windows Docker/宿主隔离实现。可行替代保留为显式授权的原版诊断，只核对版本与 initialize，不能作为安装、模型和工具支持证据。所需外部输入仍为获授权的双架构 Windows Docker 环境、供应商许可/同意依据与前述共享入口。按照快速执行约定，本轮未运行 Cargo、单元测试、打包或实机验收；新增测试留待统一回归。

## 2026-12-03 TAR.GZ 共享修复后的候选清单（显式同意接线前）

两包重新从固定 v1.0.16 官方 URL 获取，压缩字节数、归档 SHA-256、唯一文件摘要及 PE Machine 均与上表一致。原始 TAR 头没有顶层目录前缀，文件类型为常规 `0`，没有链接、稀疏或扩展头；入口后仅有零填充。原始文件名不能改成 `pool.exe` 后再作为归档成员白名单。以下完整解压流字节数包含头、文件补齐和归档结束后的零块，不能用 EXE 大小代替。

| 原生架构 | 原始成员名 | EXE 字节数 | 完整解压流字节数 | 文件后零填充字节数 |
| --- | --- | ---: | ---: | ---: |
| x64 | `pool-windows-amd64.exe` | 50,742,672 | 50,749,440 | 6,144 |
| ARM64 | `pool-windows-arm64.exe` | 46,838,160 | 46,848,000 | 9,216 |

`windows/poolside.json` 的 `candidate` 已对齐共享 `standalone` TAR.GZ 字段，包含固定 URL、压缩大小、解压大小、原始入口和完整单文件摘要清单；`bin_size` 为额外的候选审计字段，生产解析器不依赖它。顶层目标继续是 `pending`，候选的 `cli_local` 和 `session_model` 也均为 `false`，不能仅把 `status` 改为 `reviewed` 就宣称运行能力通过。探针追加精确解压大小和入口大小断言，拒绝超长/截短流，并将末尾预期失败更新为 EULA 同意入口缺失。独立测试已随字段形状更新，新增解压大小、入口大小及双架构关闭状态用例。

本轮读取的[首方安装脚本](https://downloads.poolside.ai/pool/install.ps1) SHA-256 为 `6f66d23ef04594cf0d7e259ff9d2df7be4fb1fd12dee7a8807562f873123a584`，第 22、169–190 行展示环境变量与交互同意分支，条款指向 [Poolside EULA](https://poolside.ai/eula)。此 URL 可更新，摘要只标识本次读取内容，不表示条款已接受。没有执行该脚本或任何供应商二进制。

当前首个阻塞是上述 EULA 接线，后续依次需要私有启动目录、Windows Docker 与宿主隔离、双架构原生证据。已排除把普通安装点击、进程继承环境或原始 PE 合约当作替代同意通路；原版显式诊断仍保留。只完成静态包检查、代码和测试编写，未运行安装、Cargo、单元测试、打包、实机验收或发布。

## 当前实施与待回归

本轮已完成 EULA 请求形状、公开制品身份、注册层不可绕过校验、网关接线、认证客户端传递、CLI 正常入口，以及两架构固定生产安装合约。原有空 body 安装调用继续保留；一旦提交 body 就严格解析，畸形 JSON、缺项和未知字段不能被当作无同意静默忽略。独立测试覆盖精确身份正向选择、逐字段失配、明确拒绝、缺字段/错误类型、并行或后续请求不能复用、旧安装函数拒绝、租户请求头、CLI `--yes` 不等于同意。Python 探针与模型门禁测试已适配“安装可用但模型仍关闭”。不修改任务 53/Gemini 所有的 `windows.rs`、`install.py` 或共享安装格式测试。

统一回归补：`acp-agent-registry --lib windows_poolside_`、`gateway-desktop --lib windows_poolside_`、`gateway-desktop-settings --lib acp_install_`、`cli-gateway-commands --lib desktop_acp_install_`、`llm-runtime --lib windows_poolside_`（均走 `scripts/cargo_slot.py` 且 `-j 1 --locked`），以及上文 Python 测试与双架构私有安装/拒绝探针。本轮仅通过定向 Rust/Python 静态语法、JSON 解析与 Git 差异检查；安装、模型和原生执行用例实际运行数均为零，不宣称正向安装已通过。

当前首个真实实施断点是 Poolside 引擎的 Windows Docker 与宿主隔离/私有状态；需受控 Docker 端点、等效宿主扫描限制、容器/MCP worker 与宿主进程的权限及生命周期接线。安装可交付路径已写齐，禁止以本轮安装接线为依据打开模型、技能或工具能力。任务 16 保留 `已阻塞`，未完成的模型和原生证据按后续统一回归跟踪。
