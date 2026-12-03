# Mistral Vibe 3.0.4 Windows 回执

任务 34 保持已阻塞。x64 已接入固定官方 ZIP 的生产安装和发现，自带固定 Python 与依赖，无需 PATH Python/uv。Windows 会话绑定和历史目录实现已补齐，但官方冻结包没有绑定补丁，完整 wheel 运行时尚未组装，`cli_local`、`session_model` 与工具/技能能力继续关闭。ARM64 仍缺原生发行及完整受审依赖构建。[Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/vibe.json)

## 静态制品核对

| 架构 | 来源 | 核对结果 |
| --- | --- | --- |
| x64 | GitHub 便携 ZIP | 68,150,586 字节，发布摘要与下载字节一致。423 个常规文件条目。根入口 `vibe-acp.exe`，自带 `_internal/python312.dll`、`_native.pyd` 引擎及 `vibe-rs.exe`，四项均为 PE `0x8664`。 |
| x64 | PyPI `cp312-abi3-win_amd64` wheel | 36,282,490 字节，PyPI 摘要与下载字节一致。控制台入口为 `vibe.acp.entrypoint:main`，`_native.pyd` 和 `vibe-rs.exe` 为 PE `0x8664`。 |
| ARM64 | PyPI 源码归档 | 3,518,182 字节，PyPI 摘要与下载字节一致。GitHub 便携 ZIP 和 PyPI wheel 均只发布 Windows x64。发布工作流也只配置了 Windows x64。 |

三个归档均对应发布版本 3.0.4，源码固定在 `338ad4bf0f73c4dd879d667cf7ab011555ae1751`。Vibe 源码使用 Apache-2.0。PyPI 为 wheel 和源码归档提供发布证明。便携 ZIP 的 `vibe-acp.exe` 与引擎、wheel 的引擎均无 PE 证书表，独立签名信任验证待做。发行归档中的第三方组件许可需随将来的受管制品核对。[GitHub 附件及摘要](https://github.com/mistralai/mistral-vibe/releases/expanded_assets/v3.0.4) · [PyPI 发行和证明](https://pypi.org/project/mistral-vibe/3.0.4/) · [发布工作流](https://github.com/mistralai/mistral-vibe/blob/v3.0.4/.github/workflows/release.yml) · [许可](https://github.com/mistralai/mistral-vibe/blob/v3.0.4/LICENSE)

x64 wheel 中七个历史补丁基线文件使用 CRLF，转为 LF 后与仓库固定原版 SHA-256 逐项一致，`session_model_binding.py` 在原版中缺失。便携 ZIP 的 Python 代码随入口冻结，现有源码补丁需要在冻结前应用。合约固定的是两份既有补丁的参考摘要，Windows 应用、运行和产物摘要待验证。[原始文件摘要](../../../shiju/acp-model-source/evidence/vibe/upstream-hashes.json) · [会话绑定补丁](../../../shiju/acp-model-source/evidence/vibe/mistral-vibe-3.0.4-session-binding.patch) · [GNU 宿主审批补丁](../../../../patches/acp-model-source/vibe/linux-host-approval.patch)

ARM64 源码路线还需解决 Windows 必需依赖的原生构建。3.0.4 强制 Windows 安装 `miniaudio==1.71`，该版本未发布 Windows ARM64 wheel。按源码许可和原生 MSVC 构建条件核验依赖完整性后，再固定本机原生制品及签名、摘要。x64 仿真可作独立对照。[Vibe 3.0.4 包元数据](https://pypi.org/pypi/mistral-vibe/3.0.4/json) · [miniaudio 1.71 制品](https://pypi.org/project/miniaudio/1.71/#files)

## 前轮共享断点（本轮已接通 x64 原包，受管能力仍待交付）

1. **安装与发现。** `managed_runtime/windows.rs::relative_file` 拒绝官方 ZIP 中的 `_internal/setuptools/_vendor/jaraco/text/Lorem ipsum.txt`，`NativeArtifact::validate` 的可选引擎只接受 `.exe`，Vibe 的 ACP 引擎是 `_native.pyd`。x64 原版对照保留完整冻结树，由现有 ZIP 通道验证全树摘要。最小共享改动是允许组件内部空格并继续拒绝首尾空格、设备名、路径跳转和大小写别名，按 PE DLL 规则校验引擎架构。先以标准用户私有目录预检 `--version`、协议发现及供应商登录，核实原版权限行为再决定是否发布 `cli_local`。
2. **受管版本。** Windows wheel 路线需要任务 7 的安装器增加固定 Python 3.12 与 uv 的绝对原生路径及版本/摘要约束，固定依赖 wheel 全树和哈希，禁止依赖 PATH、隐式版本解析和全局更新。核验并归一化目标 CRLF，严格匹配补丁输入和输出。优先从固定源码构建带补丁的原生可搬移 ZIP，复用现有私有暂存、全树验证与原子发布。若交付 venv，调用最终路径的私有解释器并以隔离模式直接调用固定入口，验证移动到最终位置及超过 260 字符后的启动、清理、无全局回退。受管版保留默认程序化搜索和工具执行、原生审批回调及租户政策。GNU 的审批补丁和历史 v2 直挂实验只作对照。[程序化路径基线](../skill-coexistence/vibe.md)
3. **会话权限和状态。** `model_source/profile.rs::new_for_agent` 的 Windows 私有目录目前只允许 GLM。Vibe 驱动已经写入 `VIBE_HOME`、回环令牌和 `--session-model-config`。现有供应商补丁在读取绑定文件时依赖 `os.O_NOFOLLOW`、`os.getuid()` 和 Unix 权限位，也用 `os.getuid()` 计算历史目录。Windows 需由共享宿主为已核验的 Vibe 创建并核验私有配置与稳定历史目录，提供 Windows 侧的所有者、DACL、重解析点和文件身份检查，再与供应商绑定补丁接线。历史按现有启动引用隔离，回环令牌保留在本次启动。继续拒绝自定义启动标志和未核验命令，核对实际模型及跨进程 `load`，并保留 `vibe_access.rs` 的授权和撤权规则。 `acp/controls.rs::annotate_model_source` 目前将版本说明固定为 Darwin arm64，开放能力前改为实际已核验的架构和版本。
4. **技能与真实工具。** `skill_mounts/mod.rs::validate` 目前拒绝 Windows 选择技能。仅对已校验的 Vibe 扫描器开放现有 `SHIJU_VIBE_SKILL_ROOT`，保留原生同名优先级和禁用规则。公共 `Context.coexistence` 固定 SSE，Vibe 原生历史对照使用 stdio，任务 53 应复用审计过的 Windows stdio 夹具。基线、挂载、撤除、拒绝及新进程 `session/load` 逐轮检查模型目录和原始调用 ID，确认原生读取及 MCP 结果进入下一次模型请求，拒绝时下游零执行，撤除后不可发现旧挂载。补做无登录/过期、同 ID 续聊、并发租户、按权限切换、停止、崩溃、取消、超时、网关重启及 Job 回收。按原生架构分别记录报告终态和有效用例数。

## 统一回归

可选的 `SHIJU_ACP_WINDOWS_VIBE_ARCHIVES` 指向本架构现有官方归档的绝对目录。x64 校验 ZIP 与 wheel 的归档和关键文件摘要及 PE 架构，ARM64 校验源码归档摘要。探针在 x64 走生产入口执行冷装、全树核对、发现、幂等及篡改拒绝，在 ARM64 核对安装拒绝原因；两架构均核对选模能力拒绝。x64 使用生产安装后的原版入口，用 Windows Job 核对原版的进程架构、版本、受管选模参数拒绝和子进程回收，并走网关命令诊断检查 ACP 初始化。探针为此对照设置私有 `VIBE_HOME`，关闭遥测和系统钥匙串。报告只保留状态、架构和退出码，握手证据仅限 `connected` 或 `authentication_required`。x64 以 `vibe_windows_patched_runtime_unavailable` 结束，ARM64 继续以缺原生制品结束。完整补丁运行时交付后补充会话权限、工具及恢复断言。

```powershell
py -3 scripts/verify_acp_windows.py --agent vibe --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_vibe_windows_probe.py
```

已静态核对官方制品并补写原版诊断及单测。复查共享工作区时，安装器的 ZIP 路径与 PE 门禁、私有状态与技能能力门禁仍存在，也未找到新的本 key 原生制品入口。Cargo、单元测试、打包和 Windows 实机均未运行。两架构的原生回环与真实模型均运行 0 项，协议、终态与清理待取证。

## 2026-12-03 快速接续

将此前人工核对的 wheel 补丁输入固化为 Windows 独占合约的 `patch_inputs_lf`，与历史 `upstream-hashes.json` 逐项核对。提供官方归档时，探针先验证完整归档原始摘要，再校验七个源码文件仅归一化 CRLF 后的摘要，以及原版必须不存在的 `session_model_binding.py`。缺文件、大小写别名、非普通文件、源码修改或提前注入绑定模块均拒绝；归档本身不改写。报告新增 `patch_inputs_checked`，未提供归档时为 false。补写八组正反单测场景，验证留待统一回归，未执行。

复查当前共享实现，`windows.rs::relative_file` 仍拒绝内部空格，`NativeArtifact::validate` 的引擎仍限 `.exe`，`profile.rs` 的 Windows 私有目录仍只放行 GLM。因此这次补齐的是未来受管构建前的可执行输入检查，不能证明供应商补丁在 Windows 可运行。独占探针内解压已允许受审内部空格，但生产安装器仍受共享门禁约束；wheel 路线仍缺固定 Python/uv、完整依赖及 Windows 私有状态绑定。ARM64 仍需提供原生受审制品或可审计的完整依赖构建。任务 34 保持已阻塞，恢复条件及共享修复归属沿用上文任务 53 清单。


## 生产入口与私有绑定实施

本轮在扩大的计划内授权下接通 x64，未修改通用安装格式或其他项目补丁。`windows/vibe.json` 的 x64 改为 `reviewed` 原包安装合约，保存官方 68,150,586 字节 ZIP 的完整 423 文件 SHA-256。单独的 `windows_vibe.rs` 在受保护 DACL 目录内持有安装锁，用固定系统 PowerShell、清空的环境和 Windows Job 下载并展开；不调用 PATH Python、uv、pip 或供应商代码。HTTPS 重定向、归档长度、摘要、条目类型和文件集合均受约束。发布前及发现时核对整树摘要、101 个 EXE/DLL/PYD 的本机架构和 DLL 标志，最后同卷原子发布；已有损坏安装拒绝且不自动覆盖。只有固定官方 Vibe 身份接受原包唯一的内部空格资源与 `_native.pyd`，其他 ZIP 和设备名/路径别名规则未放宽。

Windows 私有绑定使用 `windows-session-binding.patch` 及 `windows_binding.py`，原样复用 Grok 的 `windows_io.py`，其摘要固定于 `windows-overlay.json`。宿主沿用既有 `vw-session-model:<digest>`，用 `DirectoryGuard` 创建和验证 `acp-vibe-state/<digest>/sessions`，将路径经 `SHIJU_VIBE_HISTORY` 显式交给供应商补丁。请求凭据仍在短期 `VIBE_HOME`。供应商读取绑定时验证所有者、DACL、普通单链接文件和无重解析点祖先，并持有句柄；历史命名空间、会话目录和 sessions 分别核对保护 DACL并持续固定路径。保留组织模型政策、原生程序化搜索、技能优先级及 host approval；没有 Windows UID 或全局临时目录回退。Profile 创建和 configure 均先检查已受审的 session_model 能力，官方未打补丁 ZIP 无法进入这条路径。

`prepare_windows_overlay.py` 从固定 x64 wheel 的内存快照验证 CRLF 归一化输入，严格应用既有会话补丁、原生审批补丁和 Windows 专属补丁，逐阶段核对输出摘要，最后附带未改写的 Windows IO。它仅产出全新的构建代码覆盖目录，不安装依赖、不生成或推广运行时；Windows 输出父目录必须已有私有 DACL。这是未来受管 wheel 构建的输入，不能放进现有冻结 EXE 冒充补丁已生效。

本轮只做静态原料核对和代码实施：ZIP 摘要及文件表与既有固定来源一致，静态读取 101 个 PE 头均为 x64，DLL/PYD 标志符合类型。独立 Rust 用例覆盖完整合约、资源例外、能力不得提升、映像架构与 DLL 标志、私有历史复用和继承权限拒绝；Python 用例覆盖生产安装探针、绑定与历史语义、真实 Windows DACL边界及补丁输出身份。未运行 Cargo、单元测试、PowerShell 安装、打包、实机或模型验收，实际执行用例仍为 0。

剩余首个断点已从 x64 安装发现推进到完整 Windows 补丁运行时：需把已固定 wheel、代码覆盖、固定 CPython 和完整哈希依赖组装为可审计原生制品，再接入对应受管合约。ARM64 需供应商原生制品或完整依赖本机构建；不可用 x64 仿真代替。现阶段保持双架构模型、工具和技能门槛。统一回归增加：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_vibe_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_vibe_
py -3 -m unittest discover -s scripts/tests -p test_vibe_windows_*.py
```
