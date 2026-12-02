# Grok Build 1.0.77 Windows 回执

任务 24 的 x64 和 ARM64 固定 PE 已接入生产安装合约。共享提交 `cdbd137ec0` 增加单文件 PE 安装、校验和发现，两种架构均固定供应商 1.0.77 的长度、摘要及 `agent stdio`。任务仍阻塞于 Windows 私有模型状态与投影接线，`cli_local` 和 `session_model` 均保持关闭。 [Windows 合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/grok.json) · [xAI 安装脚本](https://x.ai/cli/install.ps1)

## 固定制品静态核对

| 版本 | PE 机器类型 | 官方 EXE 字节数 | EXE SHA-256 | PE 证书表中的发行者主体 |
| --- | --- | ---: | --- | --- |
| 1.0.77 | x64 `0x8664` | 181617808 | `6b757512d240a6439535ca75aad039e581d00f17ba8e937112fd0dbaadf1bc81` | X Corp. |
| 1.0.77 | ARM64 `0xaa64` | 154323088 | `ab4e5fddcd9f189fb379405a8fbfda43edf38dbbe893d302c0df697d180a6034` | X Corp. |
| 1.0.24 | x64 `0x8664` | 144390984 | `4dc9038205649ec377ae37e09661e6083ee0a9776b2cc3019e7fc8dc74236ef5` | X.AI LLC |
| 1.0.24 | ARM64 `0xaa64` | 124818760 | `221cd18e6ad9ffb50eb488fa5b154736cc6fa3a206187f06ede4c89f2f885d32` | X.AI LLC |

四个官方 EXE 的证书表均含 PKCS#7。1.0.77 的代码签名中级证书来自 GlobalSign，1.0.24 来自 SSL.com。Windows 证书链、时间戳、发行者信任和策略尚待核验。PE 静态导入项为 Windows 系统 DLL，运行时动态依赖及 Git 工具仍需用干净标准用户环境核对。 [1.0.77 x64](https://x.ai/cli/grok-1.0.77-windows-x86_64.exe) · [1.0.77 ARM64](https://x.ai/cli/grok-1.0.77-windows-aarch64.exe) · [1.0.24 x64](https://x.ai/cli/grok-1.0.24-windows-x86_64.exe) · [1.0.24 ARM64](https://x.ai/cli/grok-1.0.24-windows-aarch64.exe)

对应的四个官方 npm 平台包均声明 Apache-2.0，包内含第三方声明，下载字节与注册表的 `dist.integrity` 一致。解压的 `package/bin/grok.exe.br` 得到无证书表的 PE，其余字节与同架构、同版本的官方独立下载一致，差异限于 PE 校验和、证书目录及证书表。npm 包装器要求 Node.js 20+ 并在 postinstall 解包。受管安装优先取上表的独立 EXE，直接校验固定摘要与原生架构。Darwin arm64 同版 npm 包解出的二进制 SHA-256 与历史基线 `197c66a63e5ac46e07450b0ca21d141ce665050a412180f185dadfae1c7a5b2a` 相同。Windows 两版本的镜像均能找到 `search_tool`、`use_tool`、`mcpServers`、`session/load`、`session/resume` 等字符串。1.0.77 双架构还含历史构建标识 `50ca579fa996`。这些是静态检查结果，协议行为待实测。 [npm 1.0.77 x64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-x64/1.0.77) · [npm 1.0.77 ARM64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-arm64/1.0.77) · [npm 1.0.24 x64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-x64/1.0.24) · [npm 1.0.24 ARM64](https://registry.npmjs.org/@xai-official%2Fgrok-win32-arm64/1.0.24) · [Darwin 基线](../mcp-acceptance/grok.md)

## 任务 53 接线与回归

1. **生产安装。** `archive_format: pe` 将固定摘要的下载放入私有暂存中的唯一 `grok.exe`，复用共享架构校验和原子发布。探针依次核对冷装、生产网关发现与命令、幂等、篡改拒绝和恢复，随后以独占 `GROK_HOME` 检查原版版本和 `initialize` 诊断。双架构仍需核对标准用户/MSI 派生网关、取消和重试、重启发现、签名、授权登录及必要的 Git 依赖，再核准 `cli_local`。
2. **私有模型状态与直出。** `model_source/profile.rs::AcpLaunchProfile::new_for_agent` 当前仅给 GLM 开放 Windows DACL 构造。`drivers/grok.rs` 的持久目录和 TOML 校验仅支持 Unix，投影依赖 `/usr/bin/python3`，`projection.py` 使用 `fcntl.flock` 和 `O_NOFOLLOW`。复用共享 DACL、所有者及重解析点校验保护每个会话的状态和模型配置。为投影的独占会话锁和工具目录的共享/独占锁使用等效的 Windows 锁与拒绝重解析点的文件打开，并用受审核验的绝对 Python 入口执行。缺 Python 时直出能力应明确拒绝，且不能产生回退模型请求。复验代理绕过配置、回环令牌不传给 MCP 子进程、恢复重绑定、并发访问及取消后回收。
3. **工具、技能与能力回读。** `skill_mounts/mod.rs::validate` 拒绝全部 Windows 选集，Grok 独占适配还按平台及制品摘要验证入口。待获原生证据后，以合约为准开放已证明的适配，核对原生技能优先级、私有选集可见范围和恢复后的撤除。共享 `controls.rs::annotate_model_source` 已清除 Windows 未验证平台元数据，取得原生模型请求证据之后再回读平台。共享 `Context.coexistence` 已支持选择 stdio，待私有投影接线后可用来覆盖 Grok 回环工具，另验证远程传输及混合名单拒绝。验证无挂载、挂载、撤除、拒绝四轮，核对原生工具和 MCP 的不同结果各自按原调用 ID 回到模型，名单拒绝优先，拒绝和撤权零下游调用。 [Darwin 技能基线](../skill-coexistence/grok.md)
4. **原生会话与回收。** 分架构记录授权账户、工作区、选定模型、实际模型请求及最终会话 ID。核对新建、流式回复、取消、超时、崩溃、`load`/`resume`、网关重启恢复、SSE 重连、Job 和状态回收。回环模型和真实授权服务分开取证，另用固定 1.0.24 原版作协议差异对照。

## 待统一执行

可选的 `SHIJU_ACP_WINDOWS_GROK_EXE` 接收本架构 1.0.77 独立 EXE 的绝对路径，用于附加静态对照。生产探针检查固定安装、身份和篡改拒绝，确认两种模型来源仍被拒绝，再通过独立诊断观察原版握手。当前实现中，上述检查均达到预期时，探针以 `grok_windows_private_model_state_unavailable` 报告剩余的深度验收断点。

```powershell
py -3 scripts/verify_acp_windows.py --agent grok --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_grok_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_grok acp_onboarding_grok_
```

本轮完成静态制品审查、探针及测试编写。Cargo、单元测试、打包和 Windows 实机验收留待统一回归。两个架构的原生回环与真实服务均执行 0 项，终态、退出码、窗口权限、实际模型/会话 ID 及进程回收待取证。
