# Cortex Code 1.2.46 Windows 回执

任务 20 已阻塞。固定版本 `1.2.46+175654.6f8561fd271f` 的两个 Windows 归档均已下载，SHA-256 与 Snowflake 清单一致。每个归档的 `cortex-version.txt` 均为该版本，`cortex.exe` 的 PE 机器类型也与对应目标一致。两条生产合约保持 `pending`，候选摘要仅用于静态识别与验收。Snowflake 当前 CLI 平台文档列出 Windows 原生 x64，固定清单和 PE 证据另表明该版发行了 ARM64 文件。ARM64 的正式支持范围待供应商确认。 [官方固定清单](https://sfc-repo.snowflakecomputing.com/cortex-code-cli/a4643c4278/1.2.46%2B175654.6f8561fd271f/manifest.json) · [官方 CLI 平台](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-cli) · [官方安装脚本](https://ai.snowflake.com/static/cc-scripts/install.ps1) · [受审候选合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/cortex-code.json)

## 共享 TAR.GZ 接线后的制品复查（2026-12-03）

共享提交 `6b6773d57` 已支持固定 TAR.GZ、固定顶层目录、版本 `+` 和组件内部空格。下文早期记录中的这些共享安装缺口已解除；当前首个生产断点变为供应商原包包含 Playwright 链接，与共享提取器拒绝所有链接及未声明成员的合约不兼容。安装和两种模型来源门禁继续关闭。

本轮只读回取官方固定清单和现行 PowerShell 安装脚本，未执行脚本、下载归档或运行验证。固定清单的 `packages.windows` 仅列出如下两项，名称与摘要均与现有候选一致；`core_packages` 仅有 Linux，`sandbox_packages` 仅有 Darwin，未提供 Windows 的无链接 core 包、ZIP、MSI 或独立 EXE 替代项。此结论限于该固定清单及已查官方安装入口，不推断供应商不存在其他私有发行。 [固定清单](https://sfc-repo.snowflakecomputing.com/cortex-code-cli/a4643c4278/1.2.46%2B175654.6f8561fd271f/manifest.json)

- `amd64`: `coco-1.2.46+175654.6f8561fd271f-windows-amd64.tar.gz`，摘要 `ce7ecc4da11b151c3a9c0e3982e6d3e3d0d1e789093dd90885c9c3bd559a52de`。
- `arm64`: `coco-1.2.46+175654.6f8561fd271f-windows-arm64.tar.gz`，摘要 `0b0bc51435905ba43f6f044472ab8998322fcf75764e2ef7f70687b51034bb48`。

官方 `Get-PackageInfo` 同样只消费 `Manifest.packages`。其提取分支容忍 `tar` 的符号链接警告，只要求产生文件后继续安装，提示部分内置技能可能缺失；这条路径没有提供无链接制品，不能代替受管安装的全成员校验。脚本注释提及 WiX MSI / Inno Setup 的目录布局，但没有同版安装包 URL、摘要或配套清单，无法据此认定存在可受审替代。官方 CLI 文档仍指向该 PowerShell 入口；检索到的 Desktop 安装资料属于其他产品与版本，未作为本版 CLI 制品。 [安装脚本](https://ai.snowflake.com/static/cc-scripts/install.ps1) · [CLI 安装说明](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-cli)

已复查仓库 Cortex 补丁、受管安装入口和工作流，现有 Cortex 制备路径绑定 Darwin ARM64、Mach-O 及 Seatbelt，未找到完整且已获授权的 Windows 等价制品流程。本轮不重打包、不发布、不忽略链接，也不制作安装全文件清单或提升候选状态。需要供应商提供同版 x64、ARM64 无链接官方包、固定下载地址、SHA-256、完整依赖与资源清单，以及签名/许可和 ARM64 支持说明；若采用等价制品，另需明确授权和完整可复现的受审制备流程及输出身份。获得制品后仍须补齐 Cortex 工作区与模型/MCP 受控中继。本轮仅更新持久回执及编号卡，保留 `已阻塞`，验证继续留待统一执行。

| 目标 | 归档字节数 | 归档 SHA-256 | `cortex.exe` SHA-256 |
| --- | ---: | --- | --- |
| x64 (`0x8664`) | 170653550 | `ce7ecc4da11b151c3a9c0e3982e6d3e3d0d1e789093dd90885c9c3bd559a52de` | `ba6cca717dd389060aa6341bed7d9d34afbd24b126373f8f0a01e62c534d8cf6` |
| ARM64 (`0xaa64`) | 100486557 | `0b0bc51435905ba43f6f044472ab8998322fcf75764e2ef7f70687b51034bb48` | `0031a746a7c1db6c574a3a9a5e072c8536b7339ebd41b8f269c51c4eebbff955` |

两种入口均含 Authenticode 证书表，PKCS#7 包含 Snowflake Inc. 证书及 DigiCert 中级证书。Windows 信任链、时间戳、签名策略和许可范围仍待核对。应直接使用供应商下载地址，安装时保留同版 `node_modules`、OpenSSL 与适用的内置资源。两包都有两个 Playwright 符号链接。x64 额外包含 `rg.exe`、`rtk.exe` 与 `reladiff-runtime`，因此不能把 x64 配套清单当成 ARM64 清单。

## 任务 53 共享接线与验证缺口

1. **生产安装是首个断点。** `managed_runtime/windows.rs::NativeArtifact::validate` 要求兼容路径的版本号，现有白名单拒绝 `+`。`managed_runtime/install.py::install_windows_native` 只处理 ZIP，供应商提供带顶层目录的 TAR.GZ，包中还有含空格的文件名。最小修复是在冻结的共享安装入口支持显式归档格式和固定前缀，允许经验证的版本分隔符及经审计的普通文件名。只复制各架构固定清单中的普通文件，继续拒绝链接、重解析点、Windows 保留名、路径穿越及大小写冲突。保持私有暂存、完整文件摘要、主入口 PE 校验与原子发布。按架构补冷装、取消、重试、重启发现、幂等、缺配套及篡改拒绝，并验证 MSI 启动的网关能定位 `cortex.exe acp serve`。先核对原版入口的签名、授权登录与 ACP 握手，再决定 `cli_local`。
2. **原版协议已有静态断点。** 两个 PE 的嵌入脚本里，`newSession` 用 `cwd`、调用方会话 ID、连接名建会话，并把 `_meta` 交给 `openSession`，未消费 `mcpServers`。两者都包含 `clientTools` 的注册锚点。Mach-O 的 `apply.py` 和 `launcher.py` 依赖 Mach-O SEA 布局和 `sandbox-exec`，`mcp_bridge.py` 还使用 Unix 进程会话回收。隔离方向是复用任务 9 的 LPAC、Job 和私有 stdio，以宿主中继模型请求和经核准的工具访问。受审的 PE 入口或等效组合要绑定本次工作区、账户、模型与会话，限制可见的原生工具和注册的 MCP 工具，保留逐次审批和撤销后的禁用。两架构需各自实测授权外文件访问、进程创建和出站网络被拒绝，崩溃/取消后进程及状态回收。具备等效隔离前，驱动在写入私有模型配置前拒绝 Windows。 [官方 ACP 入口](https://docs.snowflake.com/en/user-guide/cortex-code/cortex-code-acp) · [Darwin MCP 基线](../mcp-acceptance/cortex-code.md)
3. **共享私有状态、挂载与回读。** `model_source/profile.rs::AcpLaunchProfile::new_for_agent` 的 Windows DACL 构造仍只允许 GLM。Cortex 的技能校验与发布仍限定 Darwin。复用私有 DACL 与重解析点约束，将已选技能限定在经授权的工作区，只向该会话发布，恢复时重新校验现行选集。第 53 卡已让 `controls.rs::annotate_model_source` 在 Windows 省略验收版本与平台，逐 key 回读仍须来自已核实的运行时。 [Darwin 技能基线](../skill-coexistence/cortex-code.md) · [共享接线回执](packaging.md#共享接线与证据缺口)
4. **原生实测与探针。** 第 53 卡已提供 `Context.coexistence(transport="stdio")` 及按实际传输校验的下游审计。受审 Windows Cortex 入口接通后，复用基线、挂载、撤除和拒绝四轮。挂载时核对官方 Read 与登记 MCP 的不同结果各以原调用 ID 进入模型续轮，并检查同名工具选择、cwd/会话绑定、拒绝和撤权零调用。另核对取消、超时、实际 `load`/`resume`、原会话 ID、网关重启恢复、SSE 重连及 Job 回收。回环与真实授权模型分别取证。

## 快速实施与待回归

### 2026-12-03 接续实施

复查当前共享代码，`ArchiveFormat` 仍只有 `Zip` / `Pe`，版本目录校验仍拒绝 `+`；Windows 安装脚本仍将非裸 PE 下载交给 `ZipFile`。LPAC 生产入口只提供离线、禁子进程的 EXE + 参数启动，没有 Cortex 工作区、模型和 MCP 代理。因此首个生产断点仍为固定 TAR.GZ 的安装，双架构合约保持 `pending`，模型驱动的 Windows 前置拒绝继续保留。

本次补齐候选归档探针中的原生入口身份检查：在 TAR 只读流中验证 DOS/PE 签名、头偏移及可选头边界、PE32+、EXE 标志和当前目标的 Machine；摘要仍覆盖完整入口。头前跳过的字节分块读取并参与摘要，不解包、不执行候选文件。只有归档、版本、入口摘要及架构检查全部通过才记录 `archive_checked` 和 `pe_machine`；这仍只是候选身份，不代表安装、签名信任或原生协议验收。

新增三个单元测试方法，覆盖双架构及跨块远端头、摘要匹配但架构错误、截断/越界/错误签名/DLL/非执行文件/PE32 头；归档用例同步覆盖非 PE 和错误架构。按快速执行约定，全部未运行，也未运行 Cargo、打包或实机探针。

已排查的替代路径：直接启用裸 PE 会丢失供应商配套树；复用 Darwin 补丁依赖 Mach-O 与 Seatbelt；直接使用离线 LPAC 无法承载现有 HTTP 模型中继及工具访问。这些路径均不能满足现行安全与能力合约。继续实施需要任务 53 提供带固定根目录与配套文件摘要的 TAR.GZ 安装支持，以及可承载 Cortex 的受控工作区、模型/MCP 中继；原生验收另外需要已授权的 Windows x64/ARM64 标准用户环境和供应商账号。本次不修改冻结共享文件、不提升支持矩阵，任务 20 继续阻塞。

探针先校验可选的同架构供应商归档绝对路径 `SHIJU_ACP_WINDOWS_CORTEX_ARCHIVE`。归档 SHA-256 一致后，以只读流检查固定目录中的普通文件 `cortex-version.txt` 与 `cortex.exe`，拒绝重名、链接、缺项与主入口摘要不一致。生产网关检查安装提示与拒绝原因、空启动规格、未发现运行时、验收版本与平台的省略，以及两个模型来源的广告与实际选择拒绝。负向对照达到预期时，深度验证仍应退出 1，首个断点为 `cortex_code_managed_vendor_tar_install_unavailable`。

复核共享提交 `f1695da496` 后，生产安装仍需支持固定 TAR.GZ 与含 `+` 的版本目录，并提供双架构配套文件清单。LPAC 的离线 stdio 入口缺少适用于 Cortex 的工作区、模型及 MCP 代理接线。本轮沿用既有发行证据，未重新下载归档。共编写两个 Rust 用例和六个 Python 用例，未运行 Cargo、单元测试、打包或原生探针。x64 与 ARM64 原生执行用例、回环和真实模型轮次均为 0，协商、终态、调用及回收未观测。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_cortex_code_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_cortex_code_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_cortex_code windows_cortex_code_
py -3 scripts/verify_acp_windows.py --agent cortex-code --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
