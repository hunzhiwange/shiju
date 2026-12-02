# Junie Windows 回执

JetBrains 4100.5（26.11.2）的两个发布 ZIP 已在前一轮下载，归档 SHA-256 均与官方 API 一致。两种归档在中央目录用反斜杠保存成员名，例如 `junie\junie.exe`。前一轮把原始成员名当成了 Windows 上的 `ZipInfo.filename`。复查标准库后确认，读取中央目录时 `ZipInfo` 会按 Windows 的 `os.sep` 将成员名转换为斜杠路径，并在打开成员时用 `orig_filename` 与本地文件头核对。现有 `install_windows_native` 用转换后的名称匹配文件清单，可以复用同一个生产入口。双架构安装合约已接入，两个模型来源保持关闭。 [官方发行](https://github.com/JetBrains/junie/releases/tag/4100.5) · [发行 API](https://api.github.com/repos/JetBrains/junie/releases/tags/4100.5) · [JetBrains 使用条款](https://www.jetbrains.com/legal/docs/terms/jetbrains-ai/)

| 归档 | SHA-256 | 原生包静态身份 |
| --- | --- | --- |
| Windows x64 | `8397ac593d24f3f6a42fc776f64d5f770a6e1827e620a59cd565bf7a73450e3b` | PE `0x8664`，171 个 `junie/` 常规文件，71 个 PE |
| Windows ARM64 | `d31c7c8e51d72e7cb73da2ddc9cbee427e1b3d24fd7250267147b9b1ef26d603` | PE `0xaa64`，128 个 `junie/` 常规文件，28 个 PE |

生产合约保存归档 URL、完整文件 SHA-256、`junie/junie.exe` 控制台入口和随包 `junie/runtime/bin/java.exe` 的原生身份。两架构的 `app/junie.cfg` 均从 `$APPDIR` 指定各自的版本 JAR 与 `MainKt`，内嵌 Java 版本为 21.0.11。运行目录只安装 `junie/` 下固定的文件。全部 PE 均有证书表，主 launcher、`java.exe`、`jli.dll`、`jvm.dll` 的嵌入证书包含 JetBrains s.r.o.。平台证书链、时间戳、执行策略和运行时 DLL 加载仍需原生取证。上游关于 4098.1 的未签名报告仅作历史对照。 [双架构安装合约](../../../../crates/libs/acp-agent-registry/src/managed_runtime/windows/junie.json) · [JetBrains 历史问题](https://youtrack.jetbrains.com/issue/JUNIE-6520)

## 任务 53 共享修复与验证

- 当前代码断点是受管选模缺等效的 Windows 启动与桥接路径。`launcher.py` 使用 `pwd`、`codesign`、Seatbelt、Unix 私有目录和单端口回环白名单，SHA-256 为 `e26a1a389b7ec546d88e7399ebe07624a9d0c91b7bf3c14ff4f228ff979606ae`。`mcp_bridge.py` 的 SHA-256 为 `9f65b11e373ad0330230f4c0316a59b704939b1f968b11e677355a21fcc44420`。任务 9 的 `spawn_isolated_stdio` 提供离线 LPAC 和私有标准流，其接口只接可执行路径和参数。Junie 还依赖同端口 HTTP 转接和受限文件视图。需接通受控宿主通道以提供模型、MCP 和经授权的文件访问，验证终端、私有状态、子进程和网络边界。保留 `session_control.rs` 的 `brave_mode=off` 与模型回读顺序，以及桥按会话、轮次、挂载、工具和参数消费一次性批准的语义。 `skill_mounts/mod.rs` 和 Junie 扫描器的 Darwin 目标门控需在 Windows 有等效的私有目录及只读已选技能视图后解除。 [macOS 基线](../mcp-acceptance/junie.md) · [技能共存基线](../skill-coexistence/junie.md)
- 两种架构各复验冷装、安装取消和重试、幂等、网关重启后发现、篡改拒绝和供应商登录。核对实际 Job 内的启动进程与 JRE 加载路径，并在 Smart App Control 下获取 Authenticode、信任与加载结果。通过网关验证 Safe 模式下同端口模型与 MCP 的无挂载、允许、拒绝、取消、撤除和恢复选集。保留官方只读工具及 MCP 结果进入模型续轮的原调用 ID，记录会话终态、恢复或重连行为、隔离和回收。回环与已授权真实服务分别计数。

## 快速实施与待回归

网关探针覆盖冷装、入口与 JRE 的 PE 架构及摘要、重复安装、分别篡改 JAR、`app/junie.cfg`、`runtime/bin/server/jvm.dll` 后发现和安装拒绝、逐项恢复后再发现。launcher 配置可改变 Java/JAR 启动身份，JVM DLL 是 Java 加载的执行依赖，不能仅凭两个 EXE 摘要替代它们的拒绝取证。安装拒绝必须返回校验失败，下载失败等无关错误不能算通过。每项记录固定摘要、拒绝和恢复布尔值；异常时仍恢复原字节。原版对照核对 `--version` 的版本、进程架构和回收，再经现有独立诊断入口执行 `initialize`。网关仍拒绝两个模型来源，Junie 驱动会在 Windows 写入私有模型配置前拒绝启动。上述断言符合预期时，深度验收仍报 `junie_windows_reviewed_isolation_bridge_missing`。

2026-12-03 静态复查：`acp-host-io/src/isolated_stdio/windows.rs::spawn_isolated_stdio` 仍只接收可执行路径和参数，`process-sandbox/src/windows.rs::spawn` 使用系统目录为 cwd、固定最小环境、零网络 capability 和禁止子进程策略。没有受限的 runtime/工作区/技能目录映射、私有模型配置传入或单端口宿主通道。Linux 的 `spawn_restricted_stdio` 与 Unix relay 接口不能直接用于 Windows。复用原版 `junie.exe` 只能推进独立诊断；直接解除驱动门控或改为普通宿主进程不能提供现有安全合约。下一项外部依赖是任务 53 提供上述 Windows 受控通道及生命周期接线，之后才能实现 Junie 同端口桥并解除模型与技能门控。该实施阻塞未解决，任务 17 保留。

已有三个 Windows 驱动 Rust 用例；Python 现为七个测试方法，新增四个方法分别对 JAR、配置、JVM 进行子用例：校验拒绝成功、错误接受、无关安装失败和网关异常后的原字节恢复。本轮仅编写与静态审阅，未运行 Cargo、单元测试、打包或实机验收。Windows x64 与 ARM64 的安装、协议、权限、模型、会话、MCP、技能及回收均待取证，已执行用例、回环和真实模型轮次均为 0。

```powershell
py -3 -m unittest discover -s scripts/tests -p test_junie_windows_probe.py
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p vw-acp --test onboarding_junie windows_junie_
py -3 scripts/cargo_slot.py cargo test -j 1 --locked -p llm-runtime --lib windows_junie_
py -3 scripts/verify_acp_windows.py --agent junie --gateway "$env:SHIJU_ACP_WINDOWS_GATEWAY" --expect deep
```
