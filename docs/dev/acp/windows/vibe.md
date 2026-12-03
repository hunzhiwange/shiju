# Mistral Vibe 3.0.4 Windows 回执

任务 34 已阻塞。x64 已固定两份官方候选，首个生产断点是受管安装与发现。ARM64 已固定源码，首个断点是缺少原生发行及受审构建。双架构的受管安装、`cli_local` 和 `session_model` 继续关闭。[Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/vibe.json)

## 静态制品核对

| 架构 | 来源 | 核对结果 |
| --- | --- | --- |
| x64 | GitHub 便携 ZIP | 68,150,586 字节，发布摘要与下载字节一致。423 个常规文件条目。根入口 `vibe-acp.exe`，自带 `_internal/python312.dll`、`_native.pyd` 引擎及 `vibe-rs.exe`，四项均为 PE `0x8664`。 |
| x64 | PyPI `cp312-abi3-win_amd64` wheel | 36,282,490 字节，PyPI 摘要与下载字节一致。控制台入口为 `vibe.acp.entrypoint:main`，`_native.pyd` 和 `vibe-rs.exe` 为 PE `0x8664`。 |
| ARM64 | PyPI 源码归档 | 3,518,182 字节，PyPI 摘要与下载字节一致。GitHub 便携 ZIP 和 PyPI wheel 均只发布 Windows x64。发布工作流也只配置了 Windows x64。 |

三个归档均对应发布版本 3.0.4，源码固定在 `338ad4bf0f73c4dd879d667cf7ab011555ae1751`。Vibe 源码使用 Apache-2.0。PyPI 为 wheel 和源码归档提供发布证明。便携 ZIP 的 `vibe-acp.exe` 与引擎、wheel 的引擎均无 PE 证书表，独立签名信任验证待做。发行归档中的第三方组件许可需随将来的受管制品核对。[GitHub 附件及摘要](https://github.com/mistralai/mistral-vibe/releases/expanded_assets/v3.0.4) · [PyPI 发行和证明](https://pypi.org/project/mistral-vibe/3.0.4/) · [发布工作流](https://github.com/mistralai/mistral-vibe/blob/v3.0.4/.github/workflows/release.yml) · [许可](https://github.com/mistralai/mistral-vibe/blob/v3.0.4/LICENSE)

x64 wheel 中七个历史补丁基线文件使用 CRLF，转为 LF 后与仓库固定原版 SHA-256 逐项一致，`session_model_binding.py` 在原版中缺失。便携 ZIP 的 Python 代码随入口冻结，现有源码补丁需要在冻结前应用。合约固定的是两份既有补丁的参考摘要，Windows 应用、运行和产物摘要待验证。[原始文件摘要](../../../shiju/acp-model-source/evidence/vibe/upstream-hashes.json) · [会话绑定补丁](../../../shiju/acp-model-source/evidence/vibe/mistral-vibe-3.0.4-session-binding.patch) · [GNU 宿主审批补丁](../../../../patches/acp-model-source/vibe/linux-host-approval.patch)

ARM64 源码路线还需解决 Windows 必需依赖的原生构建。3.0.4 强制 Windows 安装 `miniaudio==1.71`，该版本未发布 Windows ARM64 wheel。按源码许可和原生 MSVC 构建条件核验依赖完整性后，再固定本机原生制品及签名、摘要。x64 仿真可作独立对照。[Vibe 3.0.4 包元数据](https://pypi.org/pypi/mistral-vibe/3.0.4/json) · [miniaudio 1.71 制品](https://pypi.org/project/miniaudio/1.71/#files)

## 任务 53 共享接线

1. **安装与发现。** `managed_runtime/windows.rs::relative_file` 拒绝官方 ZIP 中的 `_internal/setuptools/_vendor/jaraco/text/Lorem ipsum.txt`，`NativeArtifact::validate` 的可选引擎只接受 `.exe`，Vibe 的 ACP 引擎是 `_native.pyd`。x64 原版对照保留完整冻结树，由现有 ZIP 通道验证全树摘要。最小共享改动是允许组件内部空格并继续拒绝首尾空格、设备名、路径跳转和大小写别名，按 PE DLL 规则校验引擎架构。先以标准用户私有目录预检 `--version`、协议发现及供应商登录，核实原版权限行为再决定是否发布 `cli_local`。
2. **受管版本。** Windows wheel 路线需要任务 7 的安装器增加固定 Python 3.12 与 uv 的绝对原生路径及版本/摘要约束，固定依赖 wheel 全树和哈希，禁止依赖 PATH、隐式版本解析和全局更新。核验并归一化目标 CRLF，严格匹配补丁输入和输出。优先从固定源码构建带补丁的原生可搬移 ZIP，复用现有私有暂存、全树验证与原子发布。若交付 venv，调用最终路径的私有解释器并以隔离模式直接调用固定入口，验证移动到最终位置及超过 260 字符后的启动、清理、无全局回退。受管版保留默认程序化搜索和工具执行、原生审批回调及租户政策。GNU 的审批补丁和历史 v2 直挂实验只作对照。[程序化路径基线](../skill-coexistence/vibe.md)
3. **会话权限和状态。** `model_source/profile.rs::new_for_agent` 的 Windows 私有目录目前只允许 GLM。Vibe 驱动已经写入 `VIBE_HOME`、回环令牌和 `--session-model-config`。现有供应商补丁在读取绑定文件时依赖 `os.O_NOFOLLOW`、`os.getuid()` 和 Unix 权限位，也用 `os.getuid()` 计算历史目录。Windows 需由共享宿主为已核验的 Vibe 创建并核验私有配置与稳定历史目录，提供 Windows 侧的所有者、DACL、重解析点和文件身份检查，再与供应商绑定补丁接线。历史按现有启动引用隔离，回环令牌保留在本次启动。继续拒绝自定义启动标志和未核验命令，核对实际模型及跨进程 `load`，并保留 `vibe_access.rs` 的授权和撤权规则。 `acp/controls.rs::annotate_model_source` 目前将版本说明固定为 Darwin arm64，开放能力前改为实际已核验的架构和版本。
4. **技能与真实工具。** `skill_mounts/mod.rs::validate` 目前拒绝 Windows 选择技能。仅对已校验的 Vibe 扫描器开放现有 `SHIJU_VIBE_SKILL_ROOT`，保留原生同名优先级和禁用规则。公共 `Context.coexistence` 固定 SSE，Vibe 原生历史对照使用 stdio，任务 53 应复用审计过的 Windows stdio 夹具。基线、挂载、撤除、拒绝及新进程 `session/load` 逐轮检查模型目录和原始调用 ID，确认原生读取及 MCP 结果进入下一次模型请求，拒绝时下游零执行，撤除后不可发现旧挂载。补做无登录/过期、同 ID 续聊、并发租户、按权限切换、停止、崩溃、取消、超时、网关重启及 Job 回收。按原生架构分别记录报告终态和有效用例数。

## 统一回归

可选的 `SHIJU_ACP_WINDOWS_VIBE_ARCHIVES` 指向本架构现有官方归档的绝对目录。x64 校验 ZIP 与 wheel 的归档和关键文件摘要及 PE 架构，ARM64 校验源码归档摘要。探针检查生产安装入口的拒绝原因、发现及选模能力。提供 x64 归档时，探针还在私有目录展开原版 ZIP，用 Windows Job 核对原版的进程架构、版本、受管选模参数拒绝和子进程回收，并走网关命令诊断检查 ACP 初始化。探针为此对照设置私有 `VIBE_HOME`，关闭遥测和系统钥匙串。报告只保留状态、架构和退出码，握手证据仅限 `connected` 或 `authentication_required`。探针仍以本架构的阻塞类别结束。共享接线后补充受管安装、会话权限、工具及恢复断言。

```powershell
py -3 scripts/verify_acp_windows.py --agent vibe --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_vibe_windows_probe.py
```

已静态核对官方制品并补写原版诊断及单测。复查共享工作区时，安装器的 ZIP 路径与 PE 门禁、私有状态与技能能力门禁仍存在，也未找到新的本 key 原生制品入口。Cargo、单元测试、打包和 Windows 实机均未运行。两架构的原生回环与真实模型均运行 0 项，协议、终态与清理待取证。

## 2026-12-03 快速接续

将此前人工核对的 wheel 补丁输入固化为 Windows 独占合约的 `patch_inputs_lf`，与历史 `upstream-hashes.json` 逐项核对。提供官方归档时，探针先验证完整归档原始摘要，再校验七个源码文件仅归一化 CRLF 后的摘要，以及原版必须不存在的 `session_model_binding.py`。缺文件、大小写别名、非普通文件、源码修改或提前注入绑定模块均拒绝；归档本身不改写。报告新增 `patch_inputs_checked`，未提供归档时为 false。补写八组正反单测场景，验证留待统一回归，未执行。

复查当前共享实现，`windows.rs::relative_file` 仍拒绝内部空格，`NativeArtifact::validate` 的引擎仍限 `.exe`，`profile.rs` 的 Windows 私有目录仍只放行 GLM。因此这次补齐的是未来受管构建前的可执行输入检查，不能证明供应商补丁在 Windows 可运行。独占探针内解压已允许受审内部空格，但生产安装器仍受共享门禁约束；wheel 路线仍缺固定 Python/uv、完整依赖及 Windows 私有状态绑定。ARM64 仍需提供原生受审制品或可审计的完整依赖构建。任务 34 保持已阻塞，恢复条件及共享修复归属沿用上文任务 53 清单。
