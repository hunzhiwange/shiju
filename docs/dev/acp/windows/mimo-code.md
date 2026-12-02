# MiMo Code 0.1.17 Windows 回执

网关固定安装 x64 和 ARM64 的原版单文件 ZIP，通过受管目录发现 `mimo.exe acp --pure`。合约只提供安装、制品核验和启动诊断，两个架构的 `cli_local`、`session_model`、原生技能和受管 MCP 均未开放。

## 制品身份

| 架构 | ZIP SHA-256 | `mimo.exe` SHA-256 | PE Machine |
| --- | --- | --- | --- |
| x64 | `0592e55bd48b1441227a00a8bbf5f5a967023d3e01960b799c59ca50abfcda4d` | `6660d301a5d934f6c87ea5039a2a5bf52fe8e088c6c66c40c0ca50c86f575650` | `0x8664` |
| ARM64 | `d8be2fd1e24435f2982bceacfa08e8dfe25a9cf66217e29d1521a5633e78e552` | `3a0c7826b3156193daff3f8bad90c1c3802fcd7646ab63ed4ecc1a3be884b1e4` | `0xaa64` |

两份 ZIP 实际下载并核对了 GitHub 发行摘要、唯一文件、PE32+ 头和架构，PE 证书目录均为空。合约固定 ZIP 和 EXE 的独立摘要，无应用补丁。版本入口由供应商 ZIP 内置，原生 EXE 路径省去 npm、Node 和 npx 包装。网关安装器沿用任务 7 的 `python.exe`、私有目录、白名单解包和安装后复验。上游在固定提交的源码使用 MIT 许可。 [固定发行](https://github.com/XiaomiMiMo/MiMo-Code/releases/tag/v0.1.17) · [固定源码许可](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/LICENSE)

## 共享接线与剩余阻塞

- **原生执行与用户授权**。供应商 `--pure` 只关闭外部插件。原版 `build` 的权限默认包含 `"*": "allow"`，ACP 只把 `permission.asked` 转交宿主。任务 53 的 `f1695da496` 已让 `ensure_desktop_native_access` 对 Windows MiMo 要求当前完全访问授权。网关请求仅在桌面上下文进入这一检查，ACP 客户端启动也仅在绑定桌面工作区时检查。Windows 合约的 `cli_local` 对所有调用者生效，因此仍关闭。启用前需在共享生产入口覆盖无桌面上下文及续接路径，使用现有可信授权并拒绝缺失或撤销授权的启动。原生回归须对照已有、撤销和无授权三种情况。 [固定权限规则](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/agent/agent.ts) · [固定 ACP 审批分发](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/acp/agent.ts) · [网关请求](../../../../crates/libs/llm-runtime/src/acp/request.rs) · [宿主原生启动](../../../../crates/libs/acp-client/src/client/process.rs)
- **会话模型与同端口桥**。原版 `acp.ts` 通过 `Server.listen` 启动 SDK 的内部 HTTP 监听。Darwin 受审补丁改为进程内 `app.fetch`。当前 Windows LPAC 从默认空能力集启动，入口仅接收可执行路径、参数与私有标准句柄，缺少给 MiMo 的私有配置及受控读路径，也无法直接沿用回环 HTTP。现有 MiMo 宿主受管分支硬门禁为 Darwin ARM64 和 Seatbelt，技能分支需要生成并追加 Seatbelt 规则。最小后续接线是复用现有 stdio-only 补丁构建并固定两份 Windows PE，在低权限进程与宿主之间增加请求绑定的私有 IPC，将现有模型/MCP 转发经此通道提供给 MiMo，同时只授予工作区与选中视图需要的读取权。保留独立凭证、目录过滤、逐次审批和取消撤销。完成后才为该路径开启技能门禁和 `session_model`。 [固定 ACP 入口](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/cli/cmd/acp.ts) · [已审补丁](../../../../patches/acp-model-source/mimo-code/stdio-only.patch) · [Windows 隔离宿主](../../../../crates/libs/acp-host-io/src/isolated_stdio/windows.rs) · [现有技能投影](../../../../crates/libs/llm-runtime/src/acp/skill_mounts/mimo_code.rs)
- **能力元数据**。任务 53 已让 `annotate_model_source` 在 Windows 省略验证版本和平台。探针断言这两个字段缺席，并对两种来源各发一次实际选择请求，核对网关因缺少已验证的入口而返回 HTTP 400。 [能力注解](../../../../crates/libs/llm-runtime/src/acp/controls.rs)

Linux 提交 `962da9586c` 提供了按调用 ID 绑定审批的候选补丁和仅限 GNU Linux 的构建入口，可供后续移植参考。当前共享工作区仍缺 Windows x64/ARM64 补丁 PE 与接收私有配置、限定文件读取和转发模型/MCP 的 AppContainer IPC 入口。 [Linux 候选构建](../../../../patches/acp-model-source/mimo-code/build-linux-candidate.py) · [任务 53 回执](packaging.md)

固定版源码已退役原生 `compose`，历史消息中的该名称会回落到默认代理，显式选择未知代理会拒绝。Windows 回归应以回读的实际模式执行 build 和 plan 目录及权限正反用例，并确认 compose 遗留消息和显式选择的各自行为。原生 shell 依环境在 PowerShell、Git Bash 与 cmd 之间选择，不能把安装或握手证据当作 shell 执行支持。 [固定代理模式](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/agent/agent.ts) · [固定 Windows Shell 选择](https://github.com/XiaomiMiMo/MiMo-Code/blob/3704f8d8854cb5c4d4a73ff82c0a1d1008b8a564/packages/cli/src/shell/shell.ts)

## 待回归

在 Windows 11 两个原生架构各执行一次。探针通过私有生产网关检查冷装、发现、重装幂等、摘要篡改拒绝、能力回读、EXE 版本和网关握手诊断。当前深度预期的首个能力缺口为 `mimo_windows_process_and_mcp_sandbox_unavailable`，前置断言失败优先报告。握手诊断不发送提示，不能作为逐工具或模型运行证据。

```powershell
py -3 scripts/verify_acp_windows.py --agent mimo-code --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
py -3 -m unittest discover -s scripts/tests -p test_mimo_code_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_mimo_code
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_mimo_code_
```

接线完成后继续验证实际模式目录、原生读取及目标 MCP 同调用 ID 回传、拒绝零转发、撤除、取消释放桥与子进程、会话恢复、网关重启后发现及账号边界。回环和已授权真实模型分别记数。此次仅静态检查制品和源码，运行验证数为零。Cargo、测试、打包、Windows 标准用户、进程退出和回收皆未执行。
