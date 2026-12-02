# Kilo Code 7.8.18 Windows 回执

任务 43 接入官方 x64 baseline 与 ARM64 独立 ZIP。x64 选择 baseline 发行物，避免把默认 x64 构建的指令集要求施加给所有 x64 主机。合约固定归档 SHA-256、`kilo.exe acp --pure` 和全部 408 个文件，包含 Console 与 Tree-sitter 资源。两架构仅 `kilo.exe` 的摘要不同。网关复用现有私有暂存、发布、发现和实际启动校验。完成安装身份校验后，网关可公布 `cli_local`，桌面运行仍要求当前完全访问授权。 [官方发布](https://github.com/Kilo-Org/kilocode/releases/tag/v7.8.18) · [发布资产](https://github.com/Kilo-Org/kilocode/releases/expanded_assets/v7.8.18) · [固定合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/kilocode.json)

| 架构 | ZIP 大小（字节） | ZIP SHA-256 | `kilo.exe` SHA-256 |
| --- | ---: | --- | --- |
| x64 baseline（PE `0x8664`） | 88996545 | `56b0403347aad3b48cb62f9034c30bd8c5a89d613d0f40248f0b6d8f73910ffe` | `5a860a2f55ce0c1a96473461cb4092b1773f3210ab073c5d8bf073166908bbb5` |
| ARM64（PE `0xaa64`） | 83643110 | `6993d78fb7c2344724b1e145a8835204a6ec394b7d2d3cf3362979beb94b6ec6` | `dc7fa32f87d76516780f1371f0b0571b333b7ce6c785f2daf3a14f97cf739caa` |

归档实测摘要与 GitHub 发布元数据一致。两个 PE 的证书表均包含 `Anaconda, Inc.` 及其 DigiCert 签发链。Windows Authenticode 信任、吊销状态和运行时辅助程序依赖待原生核验。发布源码和对应 npm 平台包声明 MIT 许可。生产入口直接执行归档里的 PE，供应商 npm 包装器与安装脚本不参与启动。Windows 合约保留上游原始字节，补丁为空。 [上游许可](https://github.com/Kilo-Org/kilocode/blob/v7.8.18/LICENSE) · [x64 baseline 平台包](https://www.npmjs.com/package/@kilocode/cli-windows-x64-baseline/v/7.8.18) · [ARM64 平台包](https://www.npmjs.com/package/@kilocode/cli-windows-arm64/v/7.8.18)

## 任务 53 接线与验证缺口

1. **私有模型与历史。** `model_source/profile.rs::AcpLaunchProfile::new_for_agent` 的 Windows 私有 profile 门禁目前只允许 GLM。Kilo Code 独占驱动已接入 DACL 目录 helper、固定入口及参数校验，并按上游规则检查 `%ProgramData%\kilo`，保留管理员配置的优先权。保持 `session_model` 关闭，直至共享 profile 放行受审入口、启动器隔离临时用户目录与 XDG 配置和持久数据，并核对租户、用户、会话、项目和选模绑定。验证管理员配置拒绝、重启前后的同一 `load` / `resume` 会话 ID、SSE 重连、并发或换目录的历史隔离和已撤销选择。 [固定版管理员配置路径](https://github.com/Kilo-Org/kilocode/blob/v7.8.18/packages/opencode/src/config/managed.ts)
2. **受限启动与技能。** `acp/request.rs` 和 `acp-client/src/client/kilocode_sandbox.rs` 把受限启动限定在 Darwin arm64，现有 `launcher.py` 依赖 Seatbelt。`skill_mounts/mod.rs::validate` 拒绝 Windows 选集。上游 `--pure` 禁外部插件，原版扫描器仍有原生技能发现。最小接线需要固定、按架构审核的 Windows 扫描器或等效只读投影，绑定获授权选集、工作区与请求修订；复用 Windows 宿主的目录、进程和回环隔离，并保留当前完全访问门禁，直到隔离验证通过。Darwin Mach-O 与 Linux ELF 补丁只作对照。为 Windows 固定补丁输入、输出、SHA-256、辅助 Git/ripgrep 的身份和 Authenticode 处理。必须核对原包与受管版、项目与全局同名优先级、空选与撤除，以及用户技能目录前后字节一致。 [上游 `--pure`](https://github.com/Kilo-Org/kilocode/blob/v7.8.18/packages/opencode/src/index.ts) · [上游技能扫描器](https://github.com/Kilo-Org/kilocode/blob/v7.8.18/packages/opencode/src/skill/index.ts) · [受审补丁说明](../../../../patches/acp-model-source/kilocode/README.md)
3. **精确名单与工具。** 固定版 Darwin 历史回执提供原生 stdio 与宿主 Streamable HTTP 桥的两类对照。任务 6 的 `Context.coexistence` 固定 SSE，任务 53 需按实测传输使用对应夹具。受限路径可复用现有逐次授权桥，绑定当前会话、修订和回合，审核同名工具与允许/拒绝名单。四轮应验证无挂载、挂载、撤除及拒绝。挂载轮让官方 `read` 与目标 MCP 的真实结果各以原调用 ID 进入同一模型续轮；拒绝、撤除和取消后核对下游计数。补做负向会话恢复、超时、崩溃、端口关闭及 Job Object 回收。 [固定版 MCP 对照](../mcp-acceptance/kilocode.md) · [固定版技能共存对照](../skill-coexistence/kilocode.md)

## 待统一回归

已编写冷装、幂等、PE 及摘要、WASM 资源篡改拒绝、恢复发现、版本进程清理、原版 `initialize` 和网关模型来源门禁断言。若这些断言符合预期，深度探针仍以 `kilocode_windows_restricted_runtime_unavailable` 退出 1。取消与重试、网关重启、MSI 下的发现、登录失效与重登、能力深度验证及 Authenticode 留待双架构原生回归。两架构原生回环和真实模型用例数均为 0，暂无 Windows 原生启动、工具调用、ACP 终态或回收观测。本轮未运行 Cargo、单元测试、部署打包或原生探针。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_kilocode_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_kilocode_
py -3 scripts/verify_acp_windows.py --agent kilocode --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
