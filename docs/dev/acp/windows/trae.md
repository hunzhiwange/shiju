# TRAE CLI Windows 固定版回执

2026-12-02，任务 51。已接入 0.121.3 原版 ZIP 的托管安装与发现，ACP 入口为 `trae-cli.exe acp serve`。深度验收留待双架构原生回归，`cli_local`、`session_model` 和技能挂载继续关闭。

## 静态制品证据

官方 PowerShell 脚本以 `PROCESSOR_ARCHITECTURE` 选择 AMD64 或 ARM64，从同一 CDN 取版本化 ZIP，再把原版 PE 复制成 `traecli.exe` 等别名。ShiJu 从双架构固定 URL 下载，逐项校验并把原版 PE 发布到现有私有托管目录。原版 PE 同时是 ACP 入口和引擎，ZIP 中只有一个常规文件。两份 PE 都包含构建提交 `72fe00ff52f56b0eb11a37bd561d4f10a4a44354`，与 Darwin 0.121.3 对照一致。两份 PE 的 Authenticode 证书表均为空，完整性依据 HTTPS 来源、ZIP 与 PE 的固定 SHA-256、机器类型和文件清单。官方用户协议及企业版服务条款适用于供应商服务，真实服务测试使用已有授权。 [官方安装脚本](https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/install.ps1) · [官方 ACP 文档](https://docs.trae.cn/cli_agent-client-protocol) · [用户协议](https://docs.trae.cn/ide_terms-of-service) · [企业版服务条款](https://docs.trae.cn/trae-enterprise_terms-of-service-for-trae-enterprise) · [Darwin 对照](../skill-coexistence/trae.md)

| 架构 | 官方 ZIP · 字节数 · SHA-256 | 原版 `trae-cli.exe` · PE machine · 字节数 · SHA-256 |
| --- | --- | --- |
| x64 | [amd64 ZIP](https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/trae-cli_0.121.3_windows_amd64.zip) · 26,009,147 · `e16c09e6af4e94096628bc6f30488fce9039adc00fd71196564698e5b67f6389` | `0x8664` · 80,476,672 · `43038813279aba9fa2198e9a0d64b4f11febb2648b1446332a4e9ae6ce04f355` |
| ARM64 | [arm64 ZIP](https://lf-cdn.trae.com.cn/obj/trae-com-cn/trae-cli/trae-cli_0.121.3_windows_arm64.zip) · 22,688,082 · `a0905d5176e5c81fb53566c5a6a749adcae01163a749f16ab5b016847664c728` | `0xaa64` · 72,188,416 · `6576184dc5968172b48ec4a9d8fe1e7dc52fd4f5b5c4b6c63e33cf4ae6684351` |

Windows 补丁为空。受管安装复用既有网关入口、Python ZIP 提取、DACL 和原子发布。ZIP 提取不要求执行供应商安装脚本或修改用户 PATH。标准用户运行时的 VC 依赖、原生工具及自更新行为须在原生机观察。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/trae.json) · [托管提取入口](../../../../crates/libs/acp-agent-registry/src/managed_runtime/install.py)

## 任务 53 共享接线

1. **供应商登录与 Windows 私有状态。** 当前可固定原版入口用于安装与诊断。两种显式模型来源在发布私有会话链路前均保持拒绝。共享 `AcpLaunchProfile::new_for_agent` 的 Windows DACL 目录当前只接入 GLM。最小接线是待原版 0.121.3 在原生 Windows 上确认配置、登录、缓存、历史目录及自更新行为后，仅为通过验证的 TRAE 入口复用 DACL、所有者和重解析点检查，明确隔离地点及供应商授权来源。优先验 `cli_local` 的已登录、未登录、失效、退出和租户隔离，并核对实际模型、进程入口和默认审批。使用原版标准用户过程确认安装、取消、重试、网关重启后发现，以及 MSI 网关没有交互终端 PATH 时对受审 Python 安装环境的诊断。 [启动配置](../../../../crates/libs/llm-runtime/src/acp/model_source/profile.rs) · [Windows 原版发现](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows.rs)
2. **会话选模。** 现有私有入口依赖 Darwin arm64 固定指令地址、Go ABI、`codesign`、POSIX 目录权限及 `sandbox-exec` 回环网络限制。Windows 当前只有原版 PE。仅在获得同版 Windows 受审私有入口和等效的仅限所绑定回环端口的网络隔离后，接入私有配置与短期中继。验原版与私有入口逐项摘要、完整参数、Windows 环境键大小写、网络拒绝、错误模型拒绝和结束后令牌撤销；核对实际回环请求与网关选模回读一致。 [Darwin 私有入口](../../../../patches/acp-model-source/trae/README.md) · [TRAE 选模驱动](../../../../crates/libs/llm-runtime/src/acp/model_source/drivers/trae.rs)
3. **技能、MCP 与原 ID 恢复。** 共享技能校验当前拒绝 Windows，TRAE 的发布器只在 Darwin arm64 建立扫描器入口。先核对 Windows 实际用户级和项目级扫描器，再按 TRAE 固定命令和参数放行经验证的私有选集，覆盖同名技能、撤除和重解析点。现有 Windows 共存夹具仅提供 SSE，对照已有 stdio 实测需补 stdio 夹具及调用 ID 审计，同时以 Windows 握手结果分别验证 HTTP 和 SSE。恢复用 `load` 或 `resume` 复用原 ACP ID，在工具执行前应用当前批准和挂载选集，分别验证网关重启、流重连和撤销后零调用。原版 `-y` 影响沙箱，保留逐工具审批。 [技能门控](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mod.rs) · [TRAE 发布器](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/trae.rs) · [Windows 探针夹具](../../../../scripts/verify_acp_windows.py) · [Darwin MCP 对照](../mcp-acceptance/trae.md)

## 统一回归

在 Windows 11 原生 x64 和 ARM64 标准用户私有工作区分别运行。探针检查安装广告、冷装、已装幂等、官方别名遮蔽、原版 PE 架构及摘要、原版版本进程与清理、摘要篡改拒绝、两种模型来源的精确拒绝及网关 ACP v1 握手分类。安装或原版诊断失败时记录首先命中的断言。前置断言均满足时，深度探针预期以 `trae_windows_reviewed_private_launch_unavailable` 结束，退出 1。握手结果只作为原版启动对照。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_trae_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_trae_
py -3 scripts/verify_acp_windows.py --agent trae --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```

深度复验覆盖原版 `initialize`、身份验证、`session/new` 与流式回复、停止/超时/崩溃、原 ID 恢复和 Job 回收。在无挂载、挂载、撤除及拒绝场景观察同轮官方读取与真实 MCP 的原调用 ID、结果和零越权执行。回环与获授权的真实服务分别记录原生进程架构、脱敏关联 ID、有效用例数、流终态、退出码与剩余进程数。

本轮只下载并静态核对两份 ZIP；Cargo、单元测试、打包与实机均未运行。x64 和 ARM64 的原生回环及真实模型用例各为 0，终态及回收待取证。
