# Kiro CLI 3.0.0 Windows 回执

x64 已接通固定 3.0.0 MSI 的只读提取、私有原子发布和内置发现，安装合约为 `reviewed`。账号、`cli_local` 和 `session_model` 仍关闭。ARM64 缺同版原生制品，保持 `pending`。任务 45 因 Windows V3 运行时身份和 ARM64 制品缺失仍为 `已阻塞`；本轮为实施交付，无 Windows 原生运行通过证据。 [Kiro 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kiro.json) · [Windows 安装器](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)

## 制品和原版基线

| 架构 | 官方来源 | 静态核对 |
| --- | --- | --- |
| x64 | [固定 3.0.0 MSI](https://prod.download.cli.kiro.dev/stable/3.0.0/kiro-cli-x86_64-pc-windows-msvc.msi) | 385466368 字节，SHA-256 `c2196d9c1337123be12b7fb74aa404b4207f337881a0f1e9dc1ad6e4db5c498d`。MSI 产品版本为 `3.0.0.0`，模板为 `x64;1033`。 |
| ARM64 | 对照同目录 `kiro-cli-aarch64-pc-windows-msvc.msi` 和 `kiro-cli-arm64-pc-windows-msvc.msi` | 两个固定地址均返回 HTTP 403。供应商 PowerShell 脚本选择 x64，所查 stable 清单也只列出 x64 MSI。当前无可固定的 ARM64 版本、散列或入口。 |

- 从 x64 MSI 的内嵌 CAB 静态提取唯一文件 `KiroCliExe`。MSI 文件表将它映射为 `kiro-cli.exe`，大小 520421560 字节，SHA-256 为 `60367fedd9f679f00c6f0d19e7c676b9ec8879514527a0917250fc06c3eff9f2`，PE Machine 为 `0x8664`。MSI 目录表默认使用 `LocalAppDataFolder\Kiro-Cli`。注册表表项在 HKCU 的 `SOFTWARE\Kiro\CLI` 保存 `InstallPath` 和 `ProductVersion`。现行引导脚本的安装提示写 Program Files，不能据此解析固定 3.0.0 的已安装路径。 [官方安装文档](https://kiro.dev/docs/getting-started/installation/) · [PowerShell 引导脚本](https://cli.kiro.dev/install.ps1) · [stable 清单](https://prod.download.cli.kiro.dev/stable/latest/manifest.json)
- MSI 的签名流含 AWS Kiro 的 Amazon Web Services 证书，PE 有证书表。证书仅做静态读取，文件签名、时间戳、证书链和 Windows 信任结果仍需核验。固定版本直接取供应商制品，重新分发的授权尚未取得。
- Darwin 3.0.0 V3 使用 `acp --agent-engine v3 --auth-method cli`，补丁基于固定的 `@kiro/agent/dist/server/acp-server.js` 和 Node。x64 PE 静态字符串同时可见 `extract-runtime`、Node 与 Bun 相关标记，以及两种 ACP server 路径片段。须在 Windows 私有目录提取并观察实际 V3 启动链后才能固定引擎、入口和补丁产出，不能沿用 Darwin 摘要。 [供应商 3.0 发布说明](https://kiro.dev/changelog/cli/3-0/) · [Darwin 补丁基线](../../../../patches/acp-model-source/kiro/patch.json) · [Darwin 技能对照](../skill-coexistence/kiro.md)

## 安装接线与后续断点

1. **x64 安装与发现已实施，待统一验证。** 新增独立 `msi` 格式：下载固定版本、检查 MSI 大小/摘要，以禁止写入及删除共享的句柄持有原件，调用系统 `WinVerifyTrust` 验证 Authenticode 信任和吊销状态。使用 `MsiOpenDatabaseW(MSIDBOPEN_READONLY)` 核对 ProductVersion、Summary Template、唯一 Media/File 行，从 `_Streams` 读取固定 `cab1.cab`。校验 CAB 摘要及唯一成员、无外部卷的头部，通过系统 `SetupIterateCabinetW` 回调仅允许 `KiroCliExe` 写到固定私有 `kiro-cli.exe`，拒绝多余成员、错误大小、提取错误和续 CAB 请求。复核 PE 大小、摘要和 x64 架构，复用现有 DACL、暂存树校验、原子发布及发现；每次发现重验身份。整个链路不创建 MSI 安装会话、不调用 msiexec、自定义动作或注册表安装逻辑，不消费原供应商全局安装目录。ZIP/PE/TAR/组件配方仍使用各自路径。 [合约分发](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs) · [只读提取](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows_msi.py) · [只读 MSI API](https://learn.microsoft.com/en-us/windows/win32/api/msiquery/nf-msiquery-msiopendatabasew) · [CAB 回调](https://learn.microsoft.com/en-us/windows/win32/setupapi/spfilenotify-fileincabinet) · [签名信任](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust)
2. **受管模型启动和状态。** `AcpLaunchProfile::new_for_agent` 的 Windows 私有目录仅放行 GLM，Kiro 驱动自己的私有目录也在非 Unix 拒绝。此外驱动要求基础参数仅为 `acp`，再追加 V3 与 CLI 参数。接线需给固定原版和会话模型使用同一套入口及参数核验，同时避免重复追加参数。复用受保护 DACL、所有者及重解析点校验保护持久状态和设置。实际 V3 Node/Bun 与脚本须各自固定，拒绝 PATH、`KIRO_KAS_NODE_PATH`、`KIRO_KAS_SERVER_PATH`、`KAS_BUNDLE_PATH`、`KIRO_AGENT_CONFIG_DIR`、`ASBX_KIRO_MANDATORY_MCPS` 等外部覆盖，按 Windows 环境键大小写规则复验。另测未登录、失效、错误引擎、并发与结束后旧中继撤销，核对网关选模回读和真实模型请求。 [启动配置](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Kiro 驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/kiro.rs)
3. **技能、权限与恢复。** 共享技能门控当前拒绝 Windows，Kiro 扫描器入口校验只传命令。绑定已审计的完整命令、参数与引擎，再按实际产物核对技能优先级和同名选择。Darwin 终端补丁对空 `args` 使用供应商的 `platform` 原始分支，Windows 必须核对实际 shell 与解析参数，保留文件、终端与审批边界。宿主 Kiro 恢复路径使用 `load` 带入当前策略与 MCP 选集。Windows 需要验证许可在回放和工具 load 前生效，撤权后无执行，同时核对 Power 与 MCP 同轮时两项结果及原调用 ID。共享 Windows MCP 夹具目前固定 SSE，Kiro Darwin 基线实测为 stdio。补 stdio 审计夹具，并依据 Windows 握手分别验收 stdio/HTTP/SSE 或明确记录不支持。 [共享技能门控](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [原生扫描器](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/kiro.rs) · [终端补丁](../../../../patches/acp-model-source/kiro/apply.py) · [宿主恢复](../../../../crates/libs/acp-client/src/client/protocol.rs) · [Darwin MCP 对照](../mcp-acceptance/kiro.md)

## 统一回归

在 Windows 11 原生 x64、ARM64 标准用户私有工作区分别运行。x64 探针走生产网关冷装、重复安装和修改末字节后的发现/安装拒绝，并在 `finally` 恢复自有夹具，核对发布入口大小、摘要、架构和固定 V3 参数。安装成功后两种模型来源仍须精确拒绝，深度验收停在 `kiro_windows_v3_runtime_unreviewed`。ARM64 继续核对安装、发现和选模关闭，停在 `kiro_windows_arm64_fixed_artifact_unavailable`。可选用 `SHIJU_ACP_WINDOWS_KIRO_MSI`、`SHIJU_ACP_WINDOWS_KIRO_EXE` 指向固定原件绝对路径做静态对照。安装探针不启动登录或业务会话。

探针按最新网关回执核对安装指引的 `unavailable_reason`。在 x64 上提供已核验的 EXE，并显式设置 `SHIJU_ACP_WINDOWS_KIRO_STOCK=1`，可补跑同版原版对照。探针将入口复制到私有目录、重验摘要和 PE，以 System32 为 PATH，检查实际进程架构、`--version` 和 Job 回收，再调用现有网关诊断发送 ACP v1 `initialize`。诊断只记录脱敏状态 `connected` 或 `authentication_required`，不会发起登录或创建会话。详细引擎和协议能力仍需原生观测。 [诊断入口](../../../../crates/libs/gateway-desktop/src/desktop.rs) · [探针](../../../../scripts/acp_windows/kiro.py)

```powershell
py -3 -m unittest discover -s scripts/tests -p test_kiro_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_kiro windows_kiro_
py -3 scripts/verify_acp_windows.py --agent kiro --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

原版对照先从已验证的私有副本查版本并向固定 V3 CLI 参数入口发送 ACP v1 `initialize`，记录进程架构、实际引擎、鉴权与挂载协商。分别从干净 PATH 和已装 CLI 环境观察网关发现。完成接线后，复测安装及登录、回环模型首条流式回复、取消与超时、崩溃及 Job 回收、网关重启续聊与 SSE 重连、会话 ID 保留。对照无挂载、挂载、撤除和拒绝，覆盖同轮 Power/MCP、load 前许可和空参数终端。回环和已授权真实服务分别归档脱敏关联 ID、有效用例数、流终态、退出码和剩余进程数。

本轮只静态核对制品并编写探针与测试。Cargo、单元测试、打包和实机均未运行。双架构原生回环和真实模型的有效用例均为 0，终态及进程回收待取证。

## 2026-12-03 接续实施

复查当前共享安装器，新增的 `archive_format = pe` 仅消费单文件 EXE，不能直接消费 MSI 或其 CAB 负载。未将 MSI 地址伪装为 PE，也未开启任一 Windows 模型来源。x64 仍需任务 53 的受审 MSI 数据提取与发布路径及实际 V3 引擎身份；ARM64 仍需同版原生制品、摘要和许可依据，或受审的源码构建。现有 Darwin 补丁不能充当 Windows 引擎证据。

本次修复 Kiro 技能扫描器对配置环境变量的精确大小写匹配：保留原有四个保留项，按 ASCII 大小写不敏感匹配，并覆盖 `KIRO_AGENT_CONFIG_DIR`、`ASBX_KIRO_MANDATORY_MCPS`。在修改技能视图环境之前拒绝冲突，避免 Windows 下小写/混合大小写的运行时与配置覆盖。已有网关生成的 `KIRO_HOME`、`KIRO_RUNTIME_DIR` 和禁用更新设置仍可使用，不扩大扫描或执行权限。新增两项独立测试，覆盖六类变量的三种拼写、空值/非空值拒绝及无冲突环境保留；测试未运行。

按快速执行约定，本轮未运行 Cargo、单元测试、打包或 Windows 实机；无新增原生用例或通过回执。统一回归追加技能测试（可在现有宿主先验证纯环境逻辑），Windows 安装与深度验收仍按上方命令执行：

```powershell
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kiro_skill_
```

## x64 MSI 实施交付（2026-12-03）

已重新下载固定供应商 MSI 做静态数据核对，MSI SHA-256 与历史记录一致。CFB 中固定流为 `cab1.cab`，384918389 字节，SHA-256 `321bdcdffe10120ab859494b81eaaa48393a7997de47d6a028b8e36dc94b6a25`。CAB 唯一成员为 `KiroCliExe`，头部记录大小 520421560，普通归档属性 `0x20`；File 表压缩属性为 512。合约固定 MSI、CAB、PE 三层身份。供应商制品直接下载到一次性安装暂存目录，不重新分发供应商二进制。

新增嵌入式生产模块 `windows_msi.py`、独立 Python 测试和注册层 Rust 测试，更新上层 onboarding 与探针。测试覆盖实际安装函数分派、签名失败先于数据库、只读打开与句柄释放、表项/摘要/长度/架构、CAB 外部卷和额外成员拒绝，以及探针冷装/幂等/篡改恢复。历史“MSI 缺接线”记录由本节取代，后续首个断点为 Windows V3 的实际 Node/Bun、脚本与补丁身份。ARM64 仍需同版原生制品或受审源码构建。

本轮未运行 Cargo、单元测试、打包或实机；仅做源文件语法与差异轻量检查，原生有效用例仍为 0。统一回归新增：

```powershell
py -3 -m unittest discover -s scripts/tests -p test_kiro_windows_msi_install.py
py -3 -m unittest discover -s scripts/tests -p test_kiro_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p acp-agent-registry --lib windows_kiro_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_kiro windows_kiro_
```
