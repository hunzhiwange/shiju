# Poolside 1.0.16 Windows 回执

2026-12-03 重新下载并静态核对了两种原生架构的固定供应商制品。共享提交 `6b6773d57` 已接入固定 TAR.GZ，当前首个生产断点改为缺少显式 EULA 同意入口。Windows 合约保留 `pending`，生产网关关闭安装、默认启动与两种模型来源。Poolside 沙箱和暂存写回实现还依赖 Unix 宿主接口。

## 制品身份

| 架构 | tar.gz SHA-256 | 归档内入口 | EXE SHA-256 | PE Machine |
| --- | --- | --- | --- | --- |
| x64 | `3e324f1a4b5855ba5363232c06461ec9d6d2ae1a341c827221e79779f8f2bc6f` | `pool-windows-amd64.exe` | `9ae5912a293958509bb17b37752db75cee96872045adc07a1b5ec5959be1b1cc` | `0x8664` |
| ARM64 | `8dc7d014ced3e9d3ced240bbc7dabaf696bf59f118bd271d9f4e8561e415d75b` | `pool-windows-arm64.exe` | `ab611bb50338e3b7bb0baa858025b6d220a97adb1e3ad3acdc5a935aae7d4368` | `0xaa64` |

两个归档的摘要与上游发布的校验表一致。静态读取各得到一个普通 PE32+ 可执行文件，两个 EXE 均有证书表，Authenticode 信任链待原生核对。上游将 Windows 标为预览。首方 PowerShell 安装器按架构选归档、检验摘要并把入口命名为 `pool.exe`，安装前要求用户接受 EULA。固定标签的公开仓库提供使用说明和授权文件，未见 Poolside 引擎构建源码。本次仅核对原版归档，Windows 补丁尚未生成。 [固定发行](https://github.com/poolsideai/pool/releases/tag/v1.0.16) · [校验表](https://github.com/poolsideai/pool/releases/download/v1.0.16/checksums.txt) · [固定版安装说明](https://github.com/poolsideai/pool/blob/v1.0.16/README.md#install) · [首方安装脚本](https://downloads.poolside.ai/pool/install.ps1) · [授权文件](https://github.com/poolsideai/pool/blob/v1.0.16/LICENSE.md)

## 共享接线与剩余阻塞

- **安装与用户同意**。共享 `NativeArtifact`、`install.py` 与 `windows_tar.py` 已支持固定 TAR.GZ 的精确压缩/解压字节数、原始成员白名单、摘要复核及私有原子发布，本 key 候选已补齐该字段形状。网关 `InstallQuery` 当前仅有 `report`、`install_id`，安装 GET/POST 未承载供应商条款、版本和用户明确同意；仓库安装路径也未发现 Poolside EULA 同意记录或专用导入入口。普通“安装”请求不能代替该确认。首方脚本的 `POOL_INSTALL_ACCEPT_EULA=1` 是其自身显式同意入口，ShiJu 不自动设置、不继承它作为本次同意凭证，也不执行脚本。需在网关及其调用者接好可核对的供应商条款同意边界，或提供用户主动完成首方安装后的固定制品受审导入，再考虑提升合约。双架构仍需冷装、取消、重试、幂等、重启发现、错误架构和摘要篡改回归。 [Windows 合约分发](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [固定制品安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py) · [网关安装接口](../../../../crates/libs/gateway-desktop/src/desktop_acp_install.rs)
- **宿主私有状态和真实隔离**。`AcpLaunchProfile::new_for_agent` 的 Windows 私有 DACL 分支目前仅接收 GLM。任务 53 可复用已有 DACL 构造处理经审查的 Poolside 启动器，并保留非受审入口的拒绝。Poolside v3 的引擎用 Unix Docker socket，启用技能后使用 Seatbelt 限制宿主扫描和激活，MCP stdio 另走受审 worker。Windows 补丁需先确认原版引擎能通过 Windows Docker 端点运行固定镜像和只读绑定，再为宿主提供等效受控通路，将引擎、MCP worker 与 Docker 容器分别纳入权限和生命周期。保留本机回环模型绑定，禁止把可控制 Docker 的端点透传给模型工具，验证重解析点拒绝、私有目录读取范围及会话结束后的回收。 [私有启动目录](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Poolside 启动器](../../../../patches/acp-model-source/poolside/launcher.py) · [MCP 桥](../../../../patches/acp-model-source/poolside/mcp_bridge.py) · [Windows 隔离标准流](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs)

共享提交 `f1695da496` 已让 Windows 能力回读省略历史版本及平台，Poolside 探针补齐这两个字段的拒绝断言。同一提交增加了 stdio 和 HTTP 验收夹具，后续可用 stdio 与 Poolside 私有 HTTP 桥对接验证。当前 AppContainer 零能力入口通过私有标准流通信，直接 Docker 端点、挂载和宿主扫描仍需受控通路。 [能力注解](../../../../crates/libs/llm-runtime/src/acp/controls.rs) · [共享验收夹具](../../../../scripts/verify_acp_windows.py) · [原生隔离回执](../mcp-acceptance/windows/native-isolation.md)

现有技能接线只将经验证的视图交给受审启动器。历史 Darwin ARM64 回执覆盖了只读技能绑定、单轮原生读与 MCP 同调用 ID 回传、单次审批，以及宿主写回前目标尚不存在。Windows 需重新证明这些行为。 [技能投影](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/poolside.rs) · [Darwin Docker 与网关回执](../skill-coexistence/poolside.md)

## 待回归

在 Windows 11 x64 与 ARM64 各用原生标准用户及对应网关运行。可将同架构原版归档的绝对路径设置为 `SHIJU_ACP_WINDOWS_POOLSIDE_ARCHIVE`，探针会检查归档、唯一 EXE、摘要和架构。生产网关探针检查安装、发现和两种模型来源的关闭行为。安装路径仍关闭时，设计的深度失败更新为 `poolside_explicit_eula_consent_unavailable`，前置断言失败会优先报告。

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

## 2026-12-03 TAR.GZ 共享修复后的候选清单

两包重新从固定 v1.0.16 官方 URL 获取，压缩字节数、归档 SHA-256、唯一文件摘要及 PE Machine 均与上表一致。原始 TAR 头没有顶层目录前缀，文件类型为常规 `0`，没有链接、稀疏或扩展头；入口后仅有零填充。原始文件名不能改成 `pool.exe` 后再作为归档成员白名单。以下完整解压流字节数包含头、文件补齐和归档结束后的零块，不能用 EXE 大小代替。

| 原生架构 | 原始成员名 | EXE 字节数 | 完整解压流字节数 | 文件后零填充字节数 |
| --- | --- | ---: | ---: | ---: |
| x64 | `pool-windows-amd64.exe` | 50,742,672 | 50,749,440 | 6,144 |
| ARM64 | `pool-windows-arm64.exe` | 46,838,160 | 46,848,000 | 9,216 |

`windows/poolside.json` 的 `candidate` 已对齐共享 `standalone` TAR.GZ 字段，包含固定 URL、压缩大小、解压大小、原始入口和完整单文件摘要清单；`bin_size` 为额外的候选审计字段，生产解析器不依赖它。顶层目标继续是 `pending`，候选的 `cli_local` 和 `session_model` 也均为 `false`，不能仅把 `status` 改为 `reviewed` 就宣称运行能力通过。探针追加精确解压大小和入口大小断言，拒绝超长/截短流，并将末尾预期失败更新为 EULA 同意入口缺失。独立测试已随字段形状更新，新增解压大小、入口大小及双架构关闭状态用例。

本轮读取的[首方安装脚本](https://downloads.poolside.ai/pool/install.ps1) SHA-256 为 `6f66d23ef04594cf0d7e259ff9d2df7be4fb1fd12dee7a8807562f873123a584`，第 22、169–190 行展示环境变量与交互同意分支，条款指向 [Poolside EULA](https://poolside.ai/eula)。此 URL 可更新，摘要只标识本次读取内容，不表示条款已接受。没有执行该脚本或任何供应商二进制。

当前首个阻塞是上述 EULA 接线，后续依次需要私有启动目录、Windows Docker 与宿主隔离、双架构原生证据。已排除把普通安装点击、进程继承环境或原始 PE 合约当作替代同意通路；原版显式诊断仍保留。只完成静态包检查、代码和测试编写，未运行安装、Cargo、单元测试、打包、实机验收或发布。
