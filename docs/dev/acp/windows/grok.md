# Grok Build 1.0.77 Windows 回执

任务 24 的 x64 和 ARM64 固定 PE 已接入生产安装合约。共享提交 `cdbd137ec0` 增加单文件 PE 安装、校验和发现，两种架构均固定供应商 1.0.77 的长度、摘要及 `agent stdio`。私有状态、固定解释器、投影锁及宿主启动边界已补接线；`cli_local` 和 `session_model` 均保持关闭，等待双架构原生回归。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/grok.json) · [xAI 安装脚本](https://x.ai/cli/install.ps1)

## 固定制品静态核对

| 版本 | PE 机器类型 | 官方 EXE 字节数 | EXE SHA-256 | PE 证书表中的发行者主体 |
| --- | --- | ---: | --- | --- |
| 1.0.77 | x64 `0x8664` | 181617808 | `6b757512d240a6439535ca75aad039e581d00f17ba8e937112fd0dbaadf1bc81` | X Corp. |
| 1.0.77 | ARM64 `0xaa64` | 154323088 | `ab4e5fddcd9f189fb379405a8fbfda43edf38dbbe893d302c0df697d180a6034` | X Corp. |
| 1.0.24 | x64 `0x8664` | 144390984 | `4dc9038205649ec377ae37e09661e6083ee0a9776b2cc3019e7fc8dc74236ef5` | X.AI LLC |
| 1.0.24 | ARM64 `0xaa64` | 124818760 | `221cd18e6ad9ffb50eb488fa5b154736cc6fa3a206187f06ede4c89f2f885d32` | X.AI LLC |

四个官方 EXE 的证书表均含 PKCS#7。1.0.77 的代码签名中级证书来自 GlobalSign，1.0.24 来自 SSL.com。Windows 证书链、时间戳、发行者信任和策略尚待核验。PE 静态导入项为 Windows 系统 DLL，运行时动态依赖及 Git 工具仍需用干净标准用户环境核对。 [1.0.77 x64](https://x.ai/cli/grok-1.0.77-windows-x86_64.exe) · [1.0.77 ARM64](https://x.ai/cli/grok-1.0.77-windows-aarch64.exe) · [1.0.24 x64](https://x.ai/cli/grok-1.0.24-windows-x86_64.exe) · [1.0.24 ARM64](https://x.ai/cli/grok-1.0.24-windows-aarch64.exe)

对应的四个官方 npm 平台包均声明 Apache-2.0，包内含第三方声明，下载字节与注册表的 `dist.integrity` 一致。解压的 `package/bin/grok.exe.br` 得到无证书表的 PE，其余字节与同架构、同版本的官方独立下载一致，差异限于 PE 校验和、证书目录及证书表。npm 包装器要求 Node.js 20+ 并在 postinstall 解包。受管安装优先取上表的独立 EXE，直接校验固定摘要与原生架构。Darwin arm64 同版 npm 包解出的二进制 SHA-256 与历史基线 `197c66a63e5ac46e07450b0ca21d141ce665050a412180f185dadfae1c7a5b2a` 相同。Windows 两版本的镜像均能找到 `search_tool`、`use_tool`、`mcpServers`、`session/load`、`session/resume` 等字符串。1.0.77 双架构还含历史构建标识 `50ca579fa996`。这些是静态检查结果，协议行为待实测。 [npm 1.0.77 x64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-x64/1.0.77) · [npm 1.0.77 ARM64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-arm64/1.0.77) · [npm 1.0.24 x64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-x64/1.0.24) · [npm 1.0.24 ARM64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-arm64/1.0.24) · [Darwin 基线](../mcp-acceptance/grok.md)

## 历史接线缺口（下方记录接续实施）

1. **生产安装。** `archive_format: pe` 将固定摘要的下载放入私有暂存中的唯一 `grok.exe`，复用共享架构校验和原子发布。探针依次核对冷装、生产网关发现与命令、幂等、篡改拒绝和恢复，再调用系统 PowerShell 的 `Get-AuthenticodeSignature`，要求 Windows 信任状态为 `Valid`、发行者为 `X Corp.` 且存在时间戳签名证书；失败时不执行原版入口。签名检查进程同样归入探针 Job，记录检查器架构、退出码及回收结果；检查器架构不能替代后续 Grok 子进程的原生架构核验。随后以独占 `GROK_HOME` 检查原版版本和 `initialize` 诊断。双架构仍需核对标准用户/MSI 派生网关、取消和重试、重启发现、签名实测、授权登录及必要的 Git 依赖，再核准 `cli_local`。
2. **私有模型状态与直出。** `model_source/profile.rs::AcpLaunchProfile::new_for_agent` 当前仅给 GLM 开放 Windows DACL 构造。`drivers/grok.rs` 的持久目录和 TOML 校验仅支持 Unix，投影依赖 `/usr/bin/python3`，`projection.py` 使用 `fcntl.flock` 和 `O_NOFOLLOW`。复用共享 DACL、所有者及重解析点校验保护每个会话的状态和模型配置。为投影的独占会话锁和工具目录的共享/独占锁使用等效的 Windows 锁与拒绝重解析点的文件打开，并用受审核验的绝对 Python 入口执行。缺 Python 时直出能力应明确拒绝，且不能产生回退模型请求。复验代理绕过配置、回环令牌不传给 MCP 子进程、恢复重绑定、并发访问及取消后回收。
3. **工具、技能与能力回读。** `skill_mounts/mod.rs::validate` 拒绝全部 Windows 选集，Grok 独占适配还按平台及制品摘要验证入口。待获原生证据后，以合约为准开放已证明的适配，核对原生技能优先级、私有选集可见范围和恢复后的撤除。共享 `controls.rs::annotate_model_source` 已清除 Windows 未验证平台元数据，取得原生模型请求证据之后再回读平台。共享 `Context.coexistence` 已支持选择 stdio，待私有投影接线后可用来覆盖 Grok 回环工具，另验证远程传输及混合名单拒绝。验证无挂载、挂载、撤除、拒绝四轮，核对原生工具和 MCP 的不同结果各自按原调用 ID 回到模型，名单拒绝优先，拒绝和撤权零下游调用。 [Darwin 技能基线](../skill-coexistence/grok.md)
4. **原生会话与回收。** 分架构记录授权账户、工作区、选定模型、实际模型请求及最终会话 ID。核对新建、流式回复、取消、超时、崩溃、`load`/`resume`、网关重启恢复、SSE 重连、Job 和状态回收。回环模型和真实授权服务分开取证，另用固定 1.0.24 原版作协议差异对照。

## 待统一执行

可选的 `SHIJU_ACP_WINDOWS_GROK_EXE` 接收本架构 1.0.77 独立 EXE 的绝对路径，用于附加静态对照。生产探针检查固定安装、身份和篡改拒绝，确认两种模型来源仍被拒绝，再通过独立诊断观察原版握手。当前实现中，上述检查均达到预期时，探针以 `grok_windows_native_projection_unverified` 报告剩余的原生验收缺口。

```powershell
py -3 scripts/verify_acp_windows.py --agent grok --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_grok_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_grok acp_onboarding_grok_
```

本轮完成静态制品审查、探针及测试编写。Cargo、单元测试、打包和 Windows 实机验收留待统一回归。两个架构的原生回环与真实服务均执行 0 项，终态、退出码、窗口权限、实际模型/会话 ID 及进程回收待取证。

## 2026-12-03 首轮接续记录

复查共享工作区后，首个实施断点仍是 `AcpLaunchProfile::new_for_agent` 的 Windows 白名单仅允许 `glm-acp-agent`，Grok 在创建配置之前即被拒绝。共享 `private_state_directory` 也仍仅支持 Unix。`windows_private_dir` 已转用 `config_runtime_paths` 的安全原语，但尚未形成 Grok 的持久状态及投影锁接线。本卡按公共归属不修改这些共享文件，两个模型来源继续关闭。

已补齐本 key 可独立实现的 Windows 原生签名检查及其正反单元用例：两架构检查路径、特殊字符路径经环境变量及 `-LiteralPath` 传递、不可信/被改/无签名、发行者不符、时间戳缺失、检查器失败及回收失败、系统检查器缺失，以及签名失败后不执行原版入口。签名回执只保存状态、发行者、时间戳布尔值与检查器回收信息。所有新增用例均未运行。

可行替代已经对照：直接使用原生 PE 的安装无需 Node，可保留；直接绕过 Python 只能使用供应商原生工具发现，不能等价替代已受审的私有工具投影；从 PATH 选择任意 Python 不能建立受审解释器身份；WSL 或 x64 仿真不能替代 ARM64 原生验收。因此本项保持实施阻塞，未将环境缺失误记为仅待回归。需要共享集成项提供 Grok 私有启动/持久目录接线，以及受审 Windows Python 绝对入口、投影文件打开与锁/撤权等效实现后，才能继续本 key 的模型和技能接线。以上不需要供应商账号便可继续开发；最终原生回执另需已授权的双架构 Windows 网关环境。

## 2026-12-03 扩大范围后的实施交付

上述启动白名单和 Unix 投影锁的实施缺口已处理。本轮修改公共 profile 的 Grok 专属分支及宿主实际启动边界，未修改共享安装器或其他 key 的模型驱动。

- **私有状态。** 创建请求文件前拒绝自定义环境并核对固定 PE 与 `agent stdio`。持久目录仍按完整 `launch_reference` 区分租户、项目、会话、供应商、模型及代次，使用共享 `DirectoryGuard` 创建和持有私有状态与普通祖先。旧 TOML 使用共享凭据文件打开检查，拒绝错误所有者、DACL、硬链接和重解析点，不修复既有不安全目录。只重新发布当前回环端口，保留原生历史。
- **固定解释器。** 独立私有命名空间固定 CPython 3.12.10 官方双架构嵌入包，包长度和摘要沿用 Hermes 候选合约中的固定值。本轮静态下载两个 ZIP 并生成每个包全部 35 个成员的摘要，未执行其中的解释器。Rust 创建私有暂存，用固定系统 PowerShell 在不含模型凭据的环境下载/解包，其进程树由已有 Windows Job 创建、超时终止和回收；随后逐文件核对 DLL、标准库 ZIP、`_pth` 等全部加载输入，并在请求期间持有文件。只执行固定绝对路径的 `python.exe -I`，不查 PATH，不加载 site。
- **锁与撤权。** Python 侧使用与共享 Rust 边界相同的所有者/单用户 DACL 检查，持有普通祖先，拒绝重解析点、硬链接、设备名和备用数据流。`LockFileEx` 实现会话独占锁及工具派发共享/撤权独占锁。Windows 用稳定策略文件中的 `active:false` 墓碑替代 Unix unlink/nlink；撤权等待既有持锁派发，随后禁止新派发。恢复与关闭撤除旧选集，受限远程名单明确返回 ACP 错误，混合传输保留原生发现。本地 MCP 子进程移除模型令牌。另修复了 `Selection` 在初始化 `snapshot` 前调用 `close()` 的既有构造错误。
- **实际启动与技能。** `acp-agent-registry::grok_windows` 在实际启动前重新核对完整 Python、内置投影和 Windows IO 脚本、模板 SHA-256、固定 PE、请求目录、完整会话引用及其对应状态叶目录。宿主子进程持有文件与目录句柄，回收 Job 后才释放。技能更新请求私有模板及摘要，并核对固定 Python、原生 PE 和模板父目录。profile 销毁也先撤销模型绑定，再释放句柄，避免阻止请求私有目录清理。

首次配置准备固定解释器；已装路径逐次验证。下载、系统策略、安装锁或身份检查失败时明确拒绝，不回退到 PATH Python 或供应商模型。既有不完整/被改的版本目录保持拒绝，不自动覆盖。准备及发布均在同一安装锁下进行：在 `PrivateTempDir` 内创建独立的私有 payload，完整校验后只释放 payload 的文件与叶目录句柄，继续持有外层暂存、命名空间及其祖先；用不带 `REPLACE_EXISTING`、`COPY_ALLOWED` 的 `MoveFileExW` 同卷无覆盖重命名发布整树。最终版本路径不会逐文件出现。准备或发布失败只清理本次私有暂存，目标不存在时可正常重试；若目标已被其他对象占据，则保留并严格校验，不修复、不删除或覆盖。

已新增独立 Rust 用例覆盖私有历史复用、继承 DACL 拒绝、全部加载文件持有与篡改/额外文件拒绝、硬链接、入口/环境拒绝，以及实际启动的作用域和引用检查。Python 用例覆盖空选集、恢复撤权、受限远程拒绝、混合传输令牌隔离和原调用 ID；另有原生 Windows 用例覆盖 DACL、硬链接、目录联接、流/设备名、祖先重命名拒绝、并发会话锁及撤权等待。

按快速执行约定，Cargo、单元测试、打包和实机均未运行；本轮不宣称测试通过。实施内容已齐备，统一回归应检查以下受影响目标，并补齐全部原生验收轴后再决定开放模型来源：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_grok_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_grok_
py -3 -m unittest discover -s patches/acp-model-source/grok -p projection_windows_test.py
py -3 -m unittest discover -s patches/acp-model-source/grok -p windows_io_test.py
py -3 -m unittest discover -s scripts/tests -p test_grok_windows_probe.py
```

两个架构的模型、ACP/MCP、技能、终态、授权和原生回收实测仍为 0 项。当前网关深度探针完成安装/签名/门禁/原版握手检查后，以 `grok_windows_native_projection_unverified` 停止，不将实施完成折算为原生能力已获证。

共享投影的 Unix 基线另在对应平台统一执行 `python3 -m unittest discover -s patches/acp-model-source/grok -p projection_test.py`；不能用其结果替代 Windows 原生文件语义回执。

## 解释器原子发布修复

已移除向最终版本目录逐文件复制的实现，修复发布失败遗留自身半成品、阻断后续重试的问题。新增独立 `grok_windows_install_tests.rs`，覆盖完整树发布与幂等、准备失败清理后重试、OS 发布失败清理后重试、非法 payload 不发布、发布前空/非空目标抢占时无覆盖、既有继承 DACL/篡改目录拒绝，以及一个安装者与 16 个竞争者之间的互斥、最终目录不可见和完成后重试发现。用例只替换下载和 OS 发布失败边界，成功发布仍使用生产的 Windows 无覆盖重命名。

本次未运行 Cargo、单元测试、打包、实机或其他验证；新增用例留待上述统一回归命令执行。不恢复已删除的编号卡，不调整能力广告。
