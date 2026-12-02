# Junie Windows 回执

任务 17 的首个代码断点在共享 Windows ZIP 安装器。JetBrains 4100.5（26.11.2）的两个发布 ZIP 已下载，归档 SHA-256 均与官方 API 一致。两种归档使用反斜杠保存成员名，例如 `junie\junie.exe`。生产 `install_windows_native` 按原始 ZIP 名精确查找文件，而 Rust Windows 合约只接受斜杠分隔的路径。任何一架构将这套制品直接标记为 `reviewed` 都会使安装入口宣告可用后报 `Windows ACP archive is missing a reviewed file`。两架构生产合约保持 `pending`。 [官方发行](https://github.com/JetBrains/junie/releases/tag/4100.5) · [发行 API](https://api.github.com/repos/JetBrains/junie/releases/tags/4100.5) · [JetBrains 使用条款](https://www.jetbrains.com/legal/docs/terms/jetbrains-ai/)

| 归档 | SHA-256 | 原生包静态身份 |
| --- | --- | --- |
| Windows x64 | `8397ac593d24f3f6a42fc776f64d5f770a6e1827e620a59cd565bf7a73450e3b` | PE `0x8664`，171 个 `junie/` 常规文件，71 个 PE |
| Windows ARM64 | `d31c7c8e51d72e7cb73da2ddc9cbee427e1b3d24fd7250267147b9b1ef26d603` | PE `0xaa64`，128 个 `junie/` 常规文件，28 个 PE |

候选清单保存归档 URL、完整文件 SHA-256、`junie/junie.exe` 控制台入口和随包 `junie/runtime/bin/java.exe` 的原生身份。两架构的 `app/junie.cfg` 均从 `$APPDIR` 指定各自的版本 JAR 与 `MainKt`，内嵌 Java 版本为 21.0.11。归档外层的批处理路径和 channel 元数据未纳入候选运行目录。全部 PE 均有证书表，主 launcher、`java.exe`、`jli.dll`、`jvm.dll` 的嵌入证书包含 JetBrains s.r.o.。平台证书链、时间戳、执行策略和运行时 DLL 加载仍需原生取证。上游关于 4098.1 的未签名报告仅作历史对照。 [双架构候选清单](../../../../patches/acp-model-source/junie/windows-artifact-candidates.json) · [JetBrains 历史问题](https://youtrack.jetbrains.com/issue/JUNIE-6520)

## 任务 53 共享修复与验证

- `managed_runtime/install.py::install_windows_native` 应对已按架构和摘要固定的 Junie ZIP 先规范化成员分隔符，再按现有清单匹配，仅以规范后的清单键构造目标路径。拒绝重复、大小写碰撞、链接、绝对路径、盘符、空路径分量和遍历路径。补正向反斜杠制品以及重复、错架构、摘要篡改和路径拒绝用例。安装和发现通过后，可从候选清单录入生产合约，先保留两种模型能力关闭。
- 现有 `launcher.py` 使用 `pwd`、`codesign`、Seatbelt、Unix 私有目录和单端口回环白名单。其 SHA-256 为 `e26a1a389b7ec546d88e7399ebe07624a9d0c91b7bf3c14ff4f228ff979606ae`。单端口桥 `mcp_bridge.py` 的 SHA-256 为 `9f65b11e373ad0330230f4c0316a59b704939b1f968b11e677355a21fcc44420`。受管选模需通过任务 9 的 Windows 隔离入口固定 launcher、JAR 与 JRE，并通过受控宿主通道连接回环模型与 MCP，验证终端、工作区、私有状态、子进程和网络边界。保留 `session_control.rs` 的 `brave_mode=off` 与模型回读顺序，以及桥按会话、轮次、挂载、工具和参数消费一次性批准的语义。 `skill_mounts/mod.rs` 和 Junie 扫描器的 Darwin 目标门控需在 Windows 有等效的私有目录及只读已选技能视图后解除。 [macOS 基线](../mcp-acceptance/junie.md) · [技能共存基线](../skill-coexistence/junie.md)
- 两种架构各复验冷装、安装取消和重试、幂等、网关重启后发现、篡改拒绝和供应商登录。核对实际 Job 内的启动进程与 JRE 加载路径，并在 Smart App Control 下获取 Authenticode、信任与加载结果。通过网关验证 Safe 模式下同端口模型与 MCP 的无挂载、允许、拒绝、取消、撤除和恢复选集。保留官方只读工具及 MCP 结果进入模型续轮的原调用 ID，记录会话终态、恢复或重连行为、隔离和回收。回环与已授权真实服务分别计数。

## 快速实施与待回归

网关使用现有生产合约拒绝安装和两个模型来源。Junie 驱动另在 Windows 写入私有模型配置前拒绝启动。探针检查公开安装、注册、发现和两种选模拒绝；基线符合预期时，深度验收仍以 `junie_windows_archive_layout_unsupported` 结束。许可证和平台诊断沿用供应商及网关授权边界。

已编写两个 Rust 用例和三个 Python 用例。本轮未运行 Cargo、单元测试、打包或实机验收。Windows x64 与 ARM64 的协议、权限、模型、会话、MCP、技能及回收均待取证，已执行用例、回环和真实模型轮次均为 0。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_junie_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_junie windows_junie_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_junie_
py -3 scripts/verify_acp_windows.py --agent junie --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
